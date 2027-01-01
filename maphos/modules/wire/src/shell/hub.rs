//! All sockets of one program, as one row of events.
//!
//! Threads only read and write bytes. The program itself is one loop around [`Hub::next`], so its state needs no lock,
//! and `counts` can only be told between two events, when everything caused by the last one has been sent.
use super::{MAX_QUEUE, RETRY, SLOW, socket};
use crate::{
    Counts, Hello, Line, LineOf, Lines, LinkCounts, Message, MessageOf, Protocol, Unreadable,
    decode, encode, id_of,
};
use serde::Serialize;
use std::borrow::ToOwned;
use std::boxed::Box;
use std::collections::BTreeMap;
use std::format;
use std::io::{self, Read, Write};
use std::marker::PhantomData;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::string::String;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use std::vec::Vec;

/// One connection of this program. Never used twice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LinkId(pub u64);

/// A socket this program listens on or connects to. Knows what is spoken there.
pub struct Port<P> {
    number: usize,
    spoken: PhantomData<fn() -> P>,
}

impl<P> Clone for Port<P> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<P> Copy for Port<P> {}

impl<P> Port<P> {
    /// Whether the event came from here.
    pub fn is<M>(&self, event: &Event<M>) -> bool {
        event.port == self.number
    }
}

/// Something that happened on a connection.
#[derive(Debug, PartialEq, Eq)]
pub struct Event<M> {
    port: usize,
    /// On which one.
    pub link: LinkId,
    /// What happened.
    pub what: What<M>,
}

/// What can happen on a connection.
#[derive(Debug, PartialEq, Eq)]
pub enum What<M> {
    /// It is there now.
    Opened {
        /// The program at the other end.
        with: String,
        /// Whether it matters for quiet. Not for `sim`.
        counted: bool,
    },
    /// A message came.
    Message(M),
    /// A line came that can't be read. It has been answered with an error already. This is for the log.
    Unreadable(Unreadable),
    /// The other end could not read or answer something from here.
    Refused {
        /// The request it is about, if known.
        id: Option<u64>,
        /// What is wrong.
        error: Unreadable,
    },
    /// It is gone. A connection that this program opened is tried again by itself.
    Closed,
}

/// Why something was not sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotSent {
    /// There is no such connection any more.
    Gone,
    /// The other end reads too slowly. The connection is being closed.
    TooSlow,
    /// It doesn't fit into a line.
    Unwritable(Unreadable),
}

enum Inner<M> {
    Opened {
        port: usize,
        link: LinkId,
        hello: Hello,
        stream: Arc<UnixStream>,
    },
    Line {
        link: LinkId,
        line: Parsed<M>,
    },
    Closed {
        link: LinkId,
    },
}

/// A line, as far as the hub cares.
enum Parsed<M> {
    AskCounts,
    Ignored,
    Error { id: Option<u64>, error: Unreadable },
    Message(M),
    Bad { id: Option<u64>, error: Unreadable },
}

struct Link {
    port: usize,
    hello: Hello,
    with: String,
    sent: u64,
    handled: u64,
    closing: bool,
    stream: Arc<UnixStream>,
    writer: Sender<Vec<u8>>,
    queued: Arc<AtomicUsize>,
}

impl Link {
    fn close(&mut self) {
        self.closing = true;
        // The reader notices, and then the program gets `Closed`.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// What the last event still needs when the program comes back for the next one.
enum Unfinished {
    Opened(usize),
    Message(LinkId),
    Closed(LinkId),
}

/// What all threads share.
struct Shared<M> {
    program: String,
    events: SyncSender<Inner<M>>,
    wake: Mutex<Option<Box<dyn Fn() + Send>>>,
    last_link: AtomicU64,
    stop: AtomicBool,
    /// Every connection that a thread reads from, also those the program doesn't know yet.
    streams: Mutex<BTreeMap<LinkId, Arc<UnixStream>>>,
}

impl<M> Shared<M> {
    /// `false` if the hub is gone.
    fn tell(&self, event: Inner<M>) -> bool {
        let told = self.events.send(event).is_ok();
        if let Ok(wake) = self.wake.lock()
            && let Some(wake) = wake.as_ref()
        {
            wake();
        }
        told
    }

    fn new_link(&self) -> LinkId {
        LinkId(self.last_link.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// Notes a new connection, so that [`Shared::end`] can shut it. `None` if the hub is gone already.
    fn keep(&self, link: LinkId, stream: UnixStream) -> Option<Arc<UnixStream>> {
        let mut streams = self.streams.lock().ok()?;
        if self.stopped() {
            return None;
        }
        let stream = Arc::new(stream);
        streams.insert(link, Arc::clone(&stream));
        Some(stream)
    }

    fn forget(&self, link: LinkId) {
        if let Ok(mut streams) = self.streams.lock() {
            streams.remove(&link);
        }
    }

    /// Ends all connections, and with them the threads that read and write. No new ones can come after this.
    fn end(&self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(mut streams) = self.streams.lock() {
            for stream in core::mem::take(&mut *streams).into_values() {
                let _ = stream.shutdown(Shutdown::Both);
            }
        }
    }
}

/// All connections of one program. `M` is the program's own type for a message from any of them.
pub struct Hub<M> {
    shared: Arc<Shared<M>>,
    events: Receiver<Inner<M>>,
    links: BTreeMap<LinkId, Link>,
    /// For each port that connects: to whom, and whether it is connected.
    outgoing: BTreeMap<usize, (String, bool)>,
    listening: Vec<(PathBuf, thread::JoinHandle<()>)>,
    ports: usize,
    unfinished: Option<Unfinished>,
    last_request: u64,
}

impl<M: Send + 'static> Hub<M> {
    /// No connections yet. `program` is the name the others will see.
    pub fn new(program: &str) -> Self {
        // Few, so that a flood waits in the socket and not in memory.
        let (sender, events) = sync_channel(64);
        Self {
            shared: Arc::new(Shared {
                program: program.to_owned(),
                events: sender,
                wake: Mutex::new(None),
                last_link: AtomicU64::new(0),
                stop: AtomicBool::new(false),
                streams: Mutex::new(BTreeMap::new()),
            }),
            events,
            links: BTreeMap::new(),
            outgoing: BTreeMap::new(),
            listening: Vec::new(),
            ports: 0,
            unfinished: None,
            last_request: 0,
        }
    }

    /// Calls `wake` from another thread whenever there may be an event. For programs whose own loop waits for
    /// something else, such as a window. They then call [`Hub::next`] with no time until it gives `None`.
    pub fn on_event(&mut self, wake: impl Fn() + Send + 'static) {
        if let Ok(mut place) = self.shared.wake.lock() {
            *place = Some(Box::new(wake));
        }
    }

    fn port<P>(&mut self) -> Port<P> {
        self.ports += 1;
        Port {
            number: self.ports,
            spoken: PhantomData,
        }
    }

    /// Listens. `wrap` turns a message from here into the program's own type.
    pub fn listen<P: Protocol>(
        &mut self,
        path: &Path,
        wrap: fn(MessageOf<P>) -> M,
    ) -> io::Result<Port<P>> {
        let listener = socket::listen(path)?;
        let port = self.port();
        let shared = Arc::clone(&self.shared);
        let thread = thread::Builder::new()
            .name(format!("listen {}", port.number))
            .spawn(move || {
                for stream in listener.incoming() {
                    if shared.stopped() {
                        return;
                    }
                    let Ok(stream) = stream else {
                        // Too many files open, for example.
                        thread::sleep(RETRY);
                        continue;
                    };
                    let link = shared.new_link();
                    let Some(stream) = shared.keep(link, stream) else {
                        return;
                    };
                    let reader = Arc::clone(&shared);
                    let started = thread::Builder::new()
                        .name(format!("read {}", link.0))
                        .spawn(move || {
                            read::<P, M>(&reader, port.number, link, &stream, None, wrap)
                        });
                    if started.is_err() {
                        // There can't be another thread. The stream is dropped, which closes it.
                        shared.forget(link);
                    }
                }
            })?;
        self.listening.push((path.to_owned(), thread));
        Ok(port)
    }

    /// Connects to the socket at `path`, and again whenever the connection is lost, until the hub is dropped.
    ///
    /// `peer` is what this program calls the other end in its counts: the name of the socket, such as `device`. Who is behind
    /// it only `sim` knows, see [`Running`](crate::Running).
    pub fn connect<P: Protocol>(
        &mut self,
        peer: &str,
        path: &Path,
        wrap: fn(MessageOf<P>) -> M,
    ) -> io::Result<Port<P>> {
        let port = self.port();
        self.outgoing.insert(port.number, (peer.to_owned(), false));
        let shared = Arc::clone(&self.shared);
        let (path, with) = (path.to_owned(), peer.to_owned());
        thread::Builder::new()
            .name(format!("connect {}", port.number))
            .spawn(move || {
                while !shared.stopped() {
                    let Ok(mut stream) = socket::connect(&path) else {
                        thread::sleep(RETRY);
                        continue;
                    };
                    let link = shared.new_link();
                    let name = format!("{}-{}-{}", shared.program, std::process::id(), link.0);
                    let hello = Hello {
                        program: shared.program.clone(),
                        link: name,
                        counted: true,
                    };
                    let line: LineOf<P> = Line::Hello(hello.clone());
                    let _ = stream.set_write_timeout(Some(SLOW));
                    let greeted = encode(&line).is_ok_and(|line| stream.write_all(&line).is_ok());
                    if greeted {
                        // Seen from here the other end is the one with the name.
                        let hello = Hello {
                            program: with.clone(),
                            ..hello
                        };
                        let Some(stream) = shared.keep(link, stream) else {
                            return;
                        };
                        read::<P, M>(&shared, port.number, link, &stream, Some(hello), wrap);
                    } else {
                        thread::sleep(RETRY);
                    }
                }
            })?;
        Ok(port)
    }

    /// The next event. `None` if none came within `wait`, or at all if it is `None`.
    ///
    /// Coming back here says that the last event is completely handled. So send everything it caused first.
    pub fn next(&mut self, wait: Option<Duration>) -> Option<Event<M>> {
        self.finish();
        let until = wait.and_then(|wait| Instant::now().checked_add(wait));
        loop {
            let inner = match until {
                None => self
                    .events
                    .recv()
                    .map_err(|_| RecvTimeoutError::Disconnected),
                Some(until) => self
                    .events
                    .recv_timeout(until.saturating_duration_since(Instant::now())),
            };
            if let Some(event) = self.take(inner.ok()?) {
                return Some(event);
            }
        }
    }

    fn finish(&mut self) {
        match self.unfinished.take() {
            Some(Unfinished::Opened(port)) => {
                if let Some((_, connected)) = self.outgoing.get_mut(&port) {
                    *connected = true;
                }
            }
            Some(Unfinished::Message(link)) => {
                if let Some(link) = self.links.get_mut(&link) {
                    link.handled += 1;
                }
            }
            Some(Unfinished::Closed(link)) => {
                self.links.remove(&link);
            }
            None => {}
        }
    }

    fn take(&mut self, inner: Inner<M>) -> Option<Event<M>> {
        match inner {
            Inner::Opened {
                port,
                link,
                hello,
                stream,
            } => {
                let (with, counted) = (hello.program.clone(), hello.counted);
                let (writer, lines) = channel();
                let queued = Arc::new(AtomicUsize::new(0));
                let (out, left) = (Arc::clone(&stream), Arc::clone(&queued));
                let started = thread::Builder::new()
                    .name(format!("write {}", link.0))
                    .spawn(move || write(&out, &lines, &left))
                    .is_ok();
                let mut new = Link {
                    port,
                    hello,
                    with: with.clone(),
                    sent: 0,
                    handled: 0,
                    closing: false,
                    stream,
                    writer,
                    queued,
                };
                if !started {
                    new.close();
                }
                self.links.insert(link, new);
                self.unfinished = Some(Unfinished::Opened(port));
                Some(Event {
                    port,
                    link,
                    what: What::Opened { with, counted },
                })
            }
            Inner::Closed { link } => {
                let entry = self.links.get_mut(&link)?;
                entry.closing = true;
                let port = entry.port;
                if let Some((_, connected)) = self.outgoing.get_mut(&port) {
                    *connected = false;
                }
                self.unfinished = Some(Unfinished::Closed(link));
                Some(Event {
                    port,
                    link,
                    what: What::Closed,
                })
            }
            Inner::Line { link, line } => {
                let port = self.links.get(&link)?.port;
                let what = match line {
                    Parsed::Ignored => return None,
                    Parsed::AskCounts => {
                        let counts = self.counts();
                        let _ = self.put(link, &Line::<(), (), ()>::Counts(counts), false);
                        return None;
                    }
                    Parsed::Message(message) => What::Message(message),
                    Parsed::Error { id, error } => What::Refused { id, error },
                    Parsed::Bad { id, error } => {
                        let _ = self.error(link, id, error.clone());
                        What::Unreadable(error)
                    }
                };
                self.unfinished = Some(Unfinished::Message(link));
                Some(Event { port, link, what })
            }
        }
    }

    /// Sends a request, and gives the number its answer will have.
    pub fn request<P: Protocol>(
        &mut self,
        _: Port<P>,
        link: LinkId,
        body: P::Request,
    ) -> Result<u64, NotSent> {
        self.last_request += 1;
        let id = self.last_request;
        let line: LineOf<P> = Line::Request { id, body };
        self.put(link, &line, true)?;
        Ok(id)
    }

    /// Answers a request. If the answer doesn't fit into a line, the other end is told so.
    pub fn answer<P: Protocol>(
        &mut self,
        _: Port<P>,
        link: LinkId,
        id: u64,
        body: P::Answer,
    ) -> Result<(), NotSent> {
        let line: LineOf<P> = Line::Answer { id, body };
        let sent = self.put(link, &line, true);
        if let Err(NotSent::Unwritable(error)) = &sent {
            let _ = self.error(link, Some(id), error.clone());
        }
        sent
    }

    /// Reports something.
    pub fn report<P: Protocol>(
        &mut self,
        _: Port<P>,
        link: LinkId,
        body: P::Report,
    ) -> Result<(), NotSent> {
        let line: LineOf<P> = Line::Report { body };
        self.put(link, &line, true)
    }

    fn error(&mut self, link: LinkId, id: Option<u64>, error: Unreadable) -> Result<(), NotSent> {
        self.put(link, &Line::<(), (), ()>::Error { id, error }, true)
    }

    fn put(&mut self, link: LinkId, line: &impl Serialize, counted: bool) -> Result<(), NotSent> {
        let link = self
            .links
            .get_mut(&link)
            .filter(|link| !link.closing)
            .ok_or(NotSent::Gone)?;
        let line = encode(line).map_err(NotSent::Unwritable)?;
        let length = line.len();
        if link.queued.fetch_add(length, Ordering::Relaxed) + length > MAX_QUEUE {
            link.close();
            return Err(NotSent::TooSlow);
        }
        if link.writer.send(line).is_err() {
            link.close();
            return Err(NotSent::Gone);
        }
        if counted {
            link.sent += 1;
        }
        Ok(())
    }

    /// What has been sent and handled so far.
    fn counts(&self) -> Counts {
        let links = self
            .links
            .values()
            .filter(|link| link.hello.counted)
            .map(|link| LinkCounts {
                link: link.hello.link.clone(),
                with: link.with.clone(),
                sent: link.sent,
                handled: link.handled,
            });
        let missing = self
            .outgoing
            .values()
            .filter(|(_, connected)| !connected)
            .map(|(with, _)| with.clone());
        Counts {
            program: self.shared.program.clone(),
            links: links.collect(),
            missing: missing.collect(),
        }
    }

    /// Waits until everything is written, or `wait` is over. For programs that are about to end.
    pub fn flush(&self, wait: Duration) -> bool {
        let start = Instant::now();
        loop {
            let left = self
                .links
                .values()
                .any(|l| !l.closing && l.queued.load(Ordering::Acquire) > 0);
            if !left || start.elapsed() > wait {
                return !left;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

impl<M> Drop for Hub<M> {
    fn drop(&mut self) {
        self.shared.end();
        // Waking the threads that listen lets them see the stop. When they have ended, the sockets are free again.
        let end = Instant::now() + Duration::from_secs(1);
        for (path, thread) in &self.listening {
            if socket::connect(path).is_ok() {
                while !thread.is_finished() && Instant::now() < end {
                    thread::sleep(Duration::from_micros(100));
                }
            }
        }
    }
}

/// Reads until the connection ends, and then closes it. `hello` is known already if this program connected.
fn read<P: Protocol, M: Send + 'static>(
    shared: &Shared<M>,
    port: usize,
    link: LinkId,
    stream: &Arc<UnixStream>,
    hello: Option<Hello>,
    wrap: fn(MessageOf<P>) -> M,
) {
    let _ = stream.set_write_timeout(Some(SLOW));
    let opened = read_lines::<P, M>(shared, port, link, stream, hello, wrap);
    let _ = stream.shutdown(Shutdown::Both);
    shared.forget(link);
    if opened {
        shared.tell(Inner::Closed { link });
    }
}

/// Says at the end whether the program was told of the connection.
fn read_lines<P: Protocol, M: Send + 'static>(
    shared: &Shared<M>,
    port: usize,
    link: LinkId,
    stream: &Arc<UnixStream>,
    hello: Option<Hello>,
    wrap: fn(MessageOf<P>) -> M,
) -> bool {
    let mut waiting = Some(Arc::clone(stream));
    let mut open = |hello: Hello| match waiting.take() {
        Some(stream) => shared.tell(Inner::Opened {
            port,
            link,
            hello,
            stream,
        }),
        None => true,
    };
    let mut opened = hello.is_some();
    if let Some(hello) = hello
        && !open(hello)
    {
        return opened;
    }
    let mut lines = Lines::new();
    let mut buffer = std::vec![0; 64 * 1024];
    'reading: loop {
        let bytes = match (&**stream).read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => buffer.get(..n).unwrap_or(&[]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        for line in lines.push(bytes) {
            let parsed = match line {
                Ok(line) => decode::<LineOf<P>>(&line).map_err(|error| (id_of(&line), error)),
                Err(error) => Err((None, error)),
            };
            let line = match parsed {
                Ok(Line::Hello(hello)) if !opened => {
                    opened = true;
                    if open(hello) {
                        continue;
                    }
                    break 'reading;
                }
                Ok(Line::Hello(_) | Line::Counts(_)) => Parsed::Ignored,
                Ok(Line::AskCounts) => Parsed::AskCounts,
                Ok(Line::Error { id, error }) => Parsed::Error { id, error },
                Ok(Line::Request { id, body }) => {
                    Parsed::Message(wrap(Message::Request { id, body }))
                }
                Ok(Line::Answer { id, body }) => {
                    Parsed::Message(wrap(Message::Answer { id, body }))
                }
                Ok(Line::Report { body }) => Parsed::Message(wrap(Message::Report { body })),
                Err((id, error)) => Parsed::Bad { id, error },
            };
            if !opened {
                // Somebody types by hand, and didn't introduce themselves.
                opened = true;
                let hello = Hello {
                    program: "unknown".to_owned(),
                    link: format!("unknown-{}", link.0),
                    counted: false,
                };
                if !open(hello) {
                    break 'reading;
                }
            }
            if !shared.tell(Inner::Line { link, line }) {
                break 'reading;
            }
        }
    }
    opened
}

/// Writes until the connection ends, or the other end takes nothing for too long.
fn write(mut stream: &UnixStream, lines: &Receiver<Vec<u8>>, queued: &AtomicUsize) {
    while let Ok(line) = lines.recv() {
        if stream.write_all(&line).is_err() {
            let _ = stream.shutdown(Shutdown::Both);
            return;
        }
        queued.fetch_sub(line.len(), Ordering::Release);
    }
}
