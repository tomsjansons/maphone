/* Play, record and set volumes, straight through the kernel's ALSA interface.
 *
 * sound                             show all settings
 * sound set NAME VALUE              VALUE is a number, on, off, a choice, or like -20dB
 * sound play FILE                   a WAV file, 16 bit; - reads it from a pipe. Without
 *                                   headphones, less below 200 Hz, as Android does, to
 *                                   protect the small speakers
 * sound tone HZ [SECONDS [DB [left|right]]]
 *                                   a sine, 1 second at -20 dB on both sides if not
 *                                   told otherwise
 * sound record FILE SECONDS [RATE]  to a WAV file, one channel
 * sound hear HZ [SECONDS [RATE]]    how loud a tone the microphone hears, and how loud
 *                                   everything else is; stores nothing
 *
 * Build: see docs/build.md
 */
#include <errno.h>
#include <fcntl.h>
#include <math.h>
#include <signal.h>
#include <sound/asound.h>
#include <sound/tlv.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>
#include <unistd.h>

#define PLAYER "/dev/snd/pcmC0D0p"
#define RECORDER "/dev/snd/pcmC0D1c"
#define MIXER "/dev/snd/controlC0"
#define PI 3.14159265358979323846

struct wav {
	char riff[4];
	uint32_t size;
	char wave[4], fmt[4];
	uint32_t fmt_size;
	uint16_t format, channels;
	uint32_t rate, bytes_per_second;
	uint16_t align, bits;
	char data[4];
	uint32_t data_size;
};

static volatile sig_atomic_t stop;
static unsigned xruns;

static void on_signal(int number)
{
	(void)number;
	stop = 1;
}

static void fail(const char *what)
{
	fprintf(stderr, "sound: %s: %s\n", what, strerror(errno));
	exit(1);
}

static void set_interval(struct snd_pcm_hw_params *p, int which, unsigned min, unsigned max)
{
	struct snd_interval *i = &p->intervals[which - SNDRV_PCM_HW_PARAM_FIRST_INTERVAL];

	i->min = min;
	i->max = max;
}

static void set_mask(struct snd_pcm_hw_params *p, int which, unsigned value)
{
	struct snd_mask *m = &p->masks[which - SNDRV_PCM_HW_PARAM_FIRST_MASK];

	memset(m, 0, sizeof *m);
	m->bits[value / 32] = 1u << value % 32;
}

/* 320 ms, so that a busy phone does not interrupt the sound */
#define PERIODS 16

static int open_pcm(const char *path, unsigned rate, unsigned channels, unsigned *period)
{
	struct snd_pcm_hw_params hw;
	struct snd_pcm_sw_params sw = { .period_step = 1, .avail_min = 1 };
	struct snd_interval *got;
	int fd = open(path, O_RDWR | O_CLOEXEC), i;

	if (fd < 0)
		fail(path);

	memset(&hw, 0, sizeof hw);
	memset(hw.masks, 0xff, sizeof hw.masks);
	for (i = SNDRV_PCM_HW_PARAM_FIRST_INTERVAL; i <= SNDRV_PCM_HW_PARAM_LAST_INTERVAL; i++)
		set_interval(&hw, i, 0, ~0u);
	hw.rmask = ~0u;
	hw.info = ~0u;
	set_mask(&hw, SNDRV_PCM_HW_PARAM_ACCESS, SNDRV_PCM_ACCESS_RW_INTERLEAVED);
	set_mask(&hw, SNDRV_PCM_HW_PARAM_FORMAT, SNDRV_PCM_FORMAT_S16_LE);
	set_interval(&hw, SNDRV_PCM_HW_PARAM_CHANNELS, channels, channels);
	set_interval(&hw, SNDRV_PCM_HW_PARAM_RATE, rate, rate);
	set_interval(&hw, SNDRV_PCM_HW_PARAM_PERIOD_SIZE, rate / 50 / 16 * 16, rate / 50 / 16 * 16);
	set_interval(&hw, SNDRV_PCM_HW_PARAM_PERIODS, PERIODS, PERIODS);
	if (ioctl(fd, SNDRV_PCM_IOCTL_HW_PARAMS, &hw) < 0) {
		fprintf(stderr, "sound: %u Hz with %u channels doesn't work here: %s\n",
			rate, channels, strerror(errno));
		exit(1);
	}
	got = &hw.intervals[SNDRV_PCM_HW_PARAM_PERIOD_SIZE - SNDRV_PCM_HW_PARAM_FIRST_INTERVAL];
	*period = got->min;

	/* Playing starts with three periods waiting, recording at once. */
	sw.start_threshold = !strcmp(path, RECORDER) ? 1 : *period * 3;
	sw.stop_threshold = *period * PERIODS;
	sw.boundary = *period * PERIODS;
	while (sw.boundary * 2 <= 0x7fffffffUL - *period * PERIODS)
		sw.boundary *= 2;
	if (ioctl(fd, SNDRV_PCM_IOCTL_SW_PARAMS, &sw) < 0 || ioctl(fd, SNDRV_PCM_IOCTL_PREPARE) < 0)
		fail(path);
	return fd;
}

static void transfer(int fd, unsigned long request, int16_t *data, unsigned frames)
{
	struct snd_xferi x = { .buf = data, .frames = frames };

	while (ioctl(fd, request, &x) < 0) {
		if (errno == EINTR && !stop)
			continue;
		if (errno == EINTR)
			return;
		/* Came too late, or the phone slept in between: start again */
		if (errno != EPIPE && errno != ESTRPIPE)
			fail("the sound stopped");
		if (errno == EPIPE)
			xruns++;
		if (ioctl(fd, SNDRV_PCM_IOCTL_PREPARE) < 0)
			fail("the sound stopped");
	}
}

static void finish_playing(int fd, unsigned channels, unsigned period)
{
	int16_t *silence = calloc(period * channels, 2);

	/* So that a short sound starts at all, and the end isn't cut off */
	for (int i = 0; i < 4 && !stop; i++)
		transfer(fd, SNDRV_PCM_IOCTL_WRITEI_FRAMES, silence, period);
	ioctl(fd, stop ? SNDRV_PCM_IOCTL_DROP : SNDRV_PCM_IOCTL_DRAIN);
	close(fd);
	if (xruns)
		fprintf(stderr, "sound: %u gaps, the data came too late\n", xruns);
}

static size_t read_all(int fd, void *data, size_t size)
{
	size_t done = 0;
	ssize_t n;

	while (done < size && !stop && (n = read(fd, (char *)data + done, size - done)) > 0)
		done += n;
	return done;
}

/* The first value of a setting, or -1 */
static long setting(const char *name)
{
	struct snd_ctl_elem_value value = { .id.iface = SNDRV_CTL_ELEM_IFACE_MIXER };
	struct snd_ctl_elem_info info = { .id.iface = SNDRV_CTL_ELEM_IFACE_MIXER };
	int fd = open(MIXER, O_RDONLY | O_CLOEXEC);
	long result = -1;

	if (fd < 0)
		return -1;
	strcpy((char *)value.id.name, name);
	strcpy((char *)info.id.name, name);
	if (!ioctl(fd, SNDRV_CTL_IOCTL_ELEM_INFO, &info) &&
	    !ioctl(fd, SNDRV_CTL_IOCTL_ELEM_READ, &value))
		result = info.type == SNDRV_CTL_ELEM_TYPE_ENUMERATED ?
			 value.value.enumerated.item[0] : value.value.integer.value[0];
	close(fd);
	return result;
}

/* A high-pass of second order (Butterworth) */
static void cut_bass(int16_t *data, unsigned frames, unsigned channels, unsigned rate)
{
	static double state[2][2];
	double k = tan(PI * 200 / rate), a = 1 / (1 + k * sqrt(2) + k * k);
	double a1 = 2 * a * (k * k - 1), a2 = a * (1 - k * sqrt(2) + k * k);

	for (unsigned i = 0; i < frames * channels; i++) {
		double *z = state[i % channels], x = data[i], y = a * x + z[0];

		z[0] = -2 * a * x - a1 * y + z[1];
		z[1] = a * x - a2 * y;
		data[i] = y > 32767 ? 32767 : y < -32768 ? -32768 : lrint(y);
	}
}

static int play(const char *path)
{
	struct { char id[4]; uint32_t size; } chunk;
	struct wav wav = { .channels = 0 };
	int in = strcmp(path, "-") ? open(path, O_RDONLY) : 0, out;
	unsigned period;
	size_t left, n, block;
	char *data;
	/* The setting "Playback Route" is 1 for the earpiece */
	int small = setting("Speaker Switch") || setting("Playback Route") == 1;

	if (in < 0)
		fail(path);
	if (read_all(in, &wav, 12) != 12 || memcmp(wav.riff, "RIFF", 4) || memcmp(wav.wave, "WAVE", 4))
		goto bad;
	while (read_all(in, &chunk, 8) == 8 && memcmp(chunk.id, "data", 4)) {
		char skip[64];
		size_t size = chunk.size + (chunk.size & 1);

		if (!memcmp(chunk.id, "fmt ", 4) && size >= 16) {
			if (read_all(in, &wav.format, 16) != 16)
				goto bad;
			size -= 16;
		}
		for (; size; size -= n)
			if (!(n = read_all(in, skip, size < sizeof skip ? size : sizeof skip)))
				goto bad;
	}
	/* 0xfffe: the same with more details after it */
	if (memcmp(chunk.id, "data", 4) || (wav.format != 1 && wav.format != 0xfffe) ||
	    wav.bits != 16 || wav.channels < 1 || wav.channels > 2)
		goto bad;

	out = open_pcm(PLAYER, wav.rate, wav.channels, &period);
	block = period * wav.channels * 2;
	data = malloc(block);
	for (left = chunk.size; left && !stop; left -= n) {
		n = read_all(in, data, left < block ? left : block);
		if (!n)
			break;
		memset(data + n, 0, block - n);
		if (small)
			cut_bass((int16_t *)data, period, wav.channels, wav.rate);
		transfer(out, SNDRV_PCM_IOCTL_WRITEI_FRAMES, (int16_t *)data, period);
	}
	finish_playing(out, wav.channels, period);
	return 0;
bad:
	fprintf(stderr, "sound: %s is not a WAV file with 16 bits and 1 or 2 channels\n", path);
	return 1;
}

/* Within one turn, as sine and cosine get slow for large numbers, too slow after minutes */
static double phase(double hz, unsigned at, unsigned rate)
{
	return 2 * PI * fmod(hz * at / rate, 1);
}

static int tone(double hz, double seconds, double db, const char *side)
{
	unsigned rate = 48000, period, total = seconds * rate, fade = rate / 50, at = 0;
	double peak = 32767 * pow(10, db / 20);
	int fd;
	int16_t *data;

	if (hz < 20 || hz > 20000 || seconds <= 0 || db > 0) {
		fprintf(stderr, "sound: 20 to 20000 Hz, and a level of 0 dB or less\n");
		return 1;
	}
	if (total < 2 * fade)
		total = 2 * fade;
	fd = open_pcm(PLAYER, rate, 2, &period);
	data = malloc(period * 4);
	while (at < total && !stop) {
		for (unsigned i = 0; i < period; i++, at++) {
			double level = at >= total ? 0 : at < fade ? (double)at / fade :
				       total - at < fade ? (double)(total - at) / fade : 1;

			data[2 * i] = lrint(peak * level * sin(phase(hz, at, rate)));
			data[2 * i + 1] = *side == 'l' ? 0 : data[2 * i];
			if (*side == 'r')
				data[2 * i] = 0;
		}
		transfer(fd, SNDRV_PCM_IOCTL_WRITEI_FRAMES, data, period);
	}
	finish_playing(fd, 2, period);
	return 0;
}

static int record(const char *path, double seconds, unsigned rate)
{
	struct wav wav = {
		.riff = { 'R', 'I', 'F', 'F' }, .wave = { 'W', 'A', 'V', 'E' },
		.fmt = { 'f', 'm', 't', ' ' }, .data = { 'd', 'a', 't', 'a' }, .fmt_size = 16,
		.format = 1, .channels = 1, .rate = rate, .bytes_per_second = rate * 2,
		.align = 2, .bits = 16,
	};
	unsigned period, left = seconds * rate;
	int out = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0600), fd;
	int16_t *data;

	if (out < 0 || write(out, &wav, sizeof wav) != sizeof wav)
		fail(path);
	fd = open_pcm(RECORDER, rate, 1, &period);
	data = malloc(period * 2);
	while (left && !stop) {
		unsigned n = left < period ? left : period;

		transfer(fd, SNDRV_PCM_IOCTL_READI_FRAMES, data, period);
		if (write(out, data, n * 2) != (ssize_t)n * 2)
			fail(path);
		wav.data_size += n * 2;
		left -= n;
	}
	close(fd);
	wav.size = wav.data_size + sizeof wav - 8;
	if (pwrite(out, &wav, sizeof wav, 0) != sizeof wav || close(out))
		fail(path);
	if (xruns)
		fprintf(stderr, "sound: %u gaps\n", xruns);
	return 0;
}

static double db(double power)
{
	return power > 0 ? 10 * log10(power) : -200;
}

static int hear(double hz, double seconds, unsigned rate)
{
	unsigned period, n = seconds * rate, at = 0, skip = rate / 4;
	double re[6] = { 0 }, im[6] = { 0 }, all = 0, window = 0, mean = 0, harmonics = 0;
	int fd;
	int16_t *data;

	if (hz < 20 || hz > rate / 2 || seconds < 0.1) {
		fprintf(stderr, "sound: 20 Hz to half the rate, and 0.1 seconds or more\n");
		return 1;
	}
	fd = open_pcm(RECORDER, rate, 1, &period);
	data = malloc(period * 2);
	while (at < n + skip && !stop) {
		transfer(fd, SNDRV_PCM_IOCTL_READI_FRAMES, data, period);
		for (unsigned i = 0; i < period && at < n + skip; i++, at++) {
			double w, x = data[i] / 32768.0;

			if (at < skip) {	/* the microphone settles */
				if (at >= skip / 2)
					mean += x / (skip - skip / 2);
				continue;
			}
			w = 0.5 - 0.5 * cos(2 * PI * (at - skip) / n);
			x = (x - mean) * w;
			window += w * w;
			all += x * x;
			for (int h = 1; h < 6 && hz * h < rate / 2; h++) {
				re[h] += x * cos(phase(hz * h, at, rate));
				im[h] += x * sin(phase(hz * h, at, rate));
			}
		}
	}
	close(fd);
	if (stop)
		return 1;
	/* Powers against a sine at full scale. A Hann window: its sum is n / 2. */
	for (int h = 1; h < 6; h++)
		re[h] = (re[h] * re[h] + im[h] * im[h]) * 16 / n / n;
	for (int h = 2; h < 6; h++)
		harmonics += re[h];
	all = all / window * 2;
	printf("%.0f Hz: %.1f dB, everything else: %.1f dB, harmonics 2 to 5: %.1f dB, offset %.4f, gaps %u\n",
	       hz, db(re[1]), db(all - re[1]), db(harmonics), mean, xruns);
	return 0;
}

/* A volume's decibels, in hundredths. Only the two scales that our drivers use. */
static double volume_db(int fd, struct snd_ctl_elem_info *info, long value)
{
	unsigned room[2 + 32] = { info->id.numid, sizeof room - 8 }, *tlv = room + 2;

	if (!(info->access & SNDRV_CTL_ELEM_ACCESS_TLV_READ) ||
	    ioctl(fd, SNDRV_CTL_IOCTL_TLV_READ, room) < 0)
		return NAN;
	if (tlv[0] == SNDRV_CTL_TLVT_DB_SCALE)
		return ((int)tlv[2] + (double)(tlv[3] & 0xffff) * value) / 100;
	if (tlv[0] == SNDRV_CTL_TLVT_DB_LINEAR)
		return value ? (int)tlv[3] / 100.0 + 20 * log10((double)value / info->value.integer.max) : -200;
	return NAN;
}

static int controls(const char *name, const char *text)
{
	struct snd_ctl_elem_list list = { .space = 0 };
	struct snd_ctl_elem_id *ids;
	int fd = open(MIXER, O_RDWR | O_CLOEXEC), found = 0;

	if (fd < 0 || ioctl(fd, SNDRV_CTL_IOCTL_ELEM_LIST, &list) < 0)
		fail(MIXER);
	ids = calloc(list.count, sizeof *ids);
	list.space = list.count;
	list.pids = ids;
	if (ioctl(fd, SNDRV_CTL_IOCTL_ELEM_LIST, &list) < 0)
		fail(MIXER);

	for (unsigned i = 0; i < list.used; i++) {
		struct snd_ctl_elem_info info = { .id = ids[i] };
		struct snd_ctl_elem_value value = { .id = ids[i] };
		char *end = "";
		long wanted;

		if (name && strcmp(name, (char *)ids[i].name))
			continue;
		if (ioctl(fd, SNDRV_CTL_IOCTL_ELEM_INFO, &info) < 0 ||
		    ioctl(fd, SNDRV_CTL_IOCTL_ELEM_READ, &value) < 0)
			fail((char *)ids[i].name);
		found = 1;

		if (name) {
			wanted = strtol(text, &end, 10);
			if (info.type == SNDRV_CTL_ELEM_TYPE_BOOLEAN && (!strcmp(text, "on") || !strcmp(text, "off"))) {
				wanted = !strcmp(text, "on");
				end = "";
			} else if (info.type == SNDRV_CTL_ELEM_TYPE_INTEGER && end != text && !strcasecmp(end, "dB")) {
				double goal = strtod(text, NULL);
				/* The highest that isn't louder */
				for (wanted = info.value.integer.max; wanted > info.value.integer.min; wanted--)
					if (volume_db(fd, &info, wanted) <= goal + 0.01)
						break;
				end = "";
			} else if (info.type == SNDRV_CTL_ELEM_TYPE_ENUMERATED) {
				end = "?";
				for (unsigned k = 0; k < info.value.enumerated.items; k++) {
					info.value.enumerated.item = k;
					ioctl(fd, SNDRV_CTL_IOCTL_ELEM_INFO, &info);
					if (!strcasecmp(text, info.value.enumerated.name)) {
						value.value.enumerated.item[0] = k;
						end = "";
					}
				}
			}
			if (*end || end == text) {
				fprintf(stderr, "sound: %s can't be %s\n", name, text);
				return 1;
			}
			if (info.type != SNDRV_CTL_ELEM_TYPE_ENUMERATED)
				for (unsigned k = 0; k < info.count; k++)
					value.value.integer.value[k] = wanted;
			if (ioctl(fd, SNDRV_CTL_IOCTL_ELEM_WRITE, &value) < 0)
				fail(name);
			ioctl(fd, SNDRV_CTL_IOCTL_ELEM_READ, &value);
		}

		printf("%-28s", ids[i].name);
		if (info.type == SNDRV_CTL_ELEM_TYPE_BOOLEAN) {
			printf("%s\n", value.value.integer.value[0] ? "on" : "off");
		} else if (info.type == SNDRV_CTL_ELEM_TYPE_ENUMERATED) {
			info.value.enumerated.item = value.value.enumerated.item[0];
			ioctl(fd, SNDRV_CTL_IOCTL_ELEM_INFO, &info);
			printf("%s (of", info.value.enumerated.name);
			for (unsigned k = 0; k < info.value.enumerated.items; k++) {
				info.value.enumerated.item = k;
				ioctl(fd, SNDRV_CTL_IOCTL_ELEM_INFO, &info);
				printf("%s %s", k ? "," : "", info.value.enumerated.name);
			}
			printf(")\n");
		} else if (info.type == SNDRV_CTL_ELEM_TYPE_INTEGER) {
			for (unsigned k = 0; k < info.count; k++)
				printf("%s%ld", k ? ", " : "", value.value.integer.value[k]);
			printf(" of %ld to %ld", info.value.integer.min, info.value.integer.max);
			if (!isnan(volume_db(fd, &info, 0)))
				printf(", %.1f dB", volume_db(fd, &info, value.value.integer.value[0]));
			printf("\n");
		} else {
			printf("?\n");
		}
	}
	if (!found && name) {
		fprintf(stderr, "sound: there is no \"%s\"; \"sound\" alone lists all\n", name);
		return 1;
	}
	return 0;
}

int main(int count, char **args)
{
	const char *what = count > 1 ? args[1] : "";
	struct sigaction act = { .sa_handler = on_signal };

	sigaction(SIGINT, &act, NULL);
	sigaction(SIGTERM, &act, NULL);
	sigaction(SIGHUP, &act, NULL);

	if (count == 1)
		return controls(NULL, NULL);
	if (!strcmp(what, "set") && count == 4)
		return controls(args[2], args[3]);
	if (!strcmp(what, "play") && count == 3)
		return play(args[2]);
	if (!strcmp(what, "tone") && count >= 3 && count <= 6)
		return tone(atof(args[2]), count > 3 ? atof(args[3]) : 1,
			    count > 4 ? atof(args[4]) : -20, count > 5 ? args[5] : "");
	if (!strcmp(what, "record") && (count == 4 || count == 5))
		return record(args[2], atof(args[3]), count > 4 ? atoi(args[4]) : 48000);
	if (!strcmp(what, "hear") && count >= 3 && count <= 5)
		return hear(atof(args[2]), count > 3 ? atof(args[3]) : 1,
			    count > 4 ? atoi(args[4]) : 48000);
	fprintf(stderr, "usage: sound\n       sound set NAME VALUE\n       sound play FILE.wav\n"
		"       sound tone HZ [SECONDS [DB [left|right]]]\n       sound record FILE.wav SECONDS [RATE]\n"
		"       sound hear HZ [SECONDS [RATE]]\n");
	return 1;
}
