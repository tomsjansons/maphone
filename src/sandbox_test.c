/* Do the kernel's tools for sandboxes really hold? Tries each on itself and says so.
 *
 *   sandbox_test            needs root, control groups at /sys/fs/cgroup, and room in /tmp
 *
 * Landlock: a program gives up everything but reading one folder, and a TCP port.
 * seccomp: a filter refuses one system call, and another one ends the program.
 * Control groups: a limit on memory, on processes and on processor time.
 * Namespaces: a program that sees only itself, and no network. */
#define _GNU_SOURCE
#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <linux/filter.h>
#include <linux/landlock.h>
#include <linux/seccomp.h>
#include <sched.h>
#include <signal.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/prctl.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define GROUP "/sys/fs/cgroup/sandbox_test"

static int failed;

static void result(int good, const char *what)
{
	printf("%s %s\n", good ? "OK  " : "FAIL", what);
	failed |= !good;
}

/* Runs a part in a process of its own. Returns what waitpid() says. */
static int apart(int (*part)(void))
{
	int status = -1;
	fflush(stdout);
	pid_t pid = fork();
	if (!pid)
		_exit(part());
	waitpid(pid, &status, 0);
	return status;
}

static int can_read(const char *path)
{
	char byte;
	int file = open(path, O_RDONLY), got = file >= 0 && read(file, &byte, 1) == 1;
	if (file >= 0)
		close(file);
	return got;
}

static int can_listen(int port)
{
	struct sockaddr_in to = { .sin_family = AF_INET, .sin_port = htons(port),
				  .sin_addr.s_addr = htonl(INADDR_LOOPBACK) };
	int s = socket(AF_INET, SOCK_STREAM, 0), done = bind(s, (struct sockaddr *)&to, sizeof(to)) == 0;
	close(s);
	return done;
}

/* Every part below returns 0 if all went as it should, else a number that says where not. */
static int still_shut(void)
{
	return can_read("/tmp/sandbox/shut/file");
}

static int landlock(void)
{
	struct landlock_ruleset_attr all = {
		.handled_access_fs = LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_READ_DIR |
				     LANDLOCK_ACCESS_FS_WRITE_FILE | LANDLOCK_ACCESS_FS_MAKE_REG,
		.handled_access_net = LANDLOCK_ACCESS_NET_BIND_TCP,
	};
	struct landlock_path_beneath_attr folder = {
		.allowed_access = LANDLOCK_ACCESS_FS_READ_FILE | LANDLOCK_ACCESS_FS_READ_DIR,
		.parent_fd = open("/tmp/sandbox/open", O_PATH),
	};
	int rules = syscall(SYS_landlock_create_ruleset, &all, sizeof(all), 0);

	if (!can_read("/tmp/sandbox/open/file") || !can_read("/tmp/sandbox/shut/file") || !can_listen(4711))
		return 1;
	if (rules < 0 || syscall(SYS_landlock_add_rule, rules, LANDLOCK_RULE_PATH_BENEATH, &folder, 0))
		return 2;
	prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
	if (syscall(SYS_landlock_restrict_self, rules, 0))
		return 3;
	if (!can_read("/tmp/sandbox/open/file"))
		return 4;
	if (can_read("/tmp/sandbox/shut/file") || errno != EACCES)
		return 5;
	if (open("/tmp/sandbox/open/new", O_WRONLY | O_CREAT, 0600) >= 0)
		return 6;
	if (can_listen(4711))
		return 7;
	/* A child of it must be held as well */
	return apart(still_shut) ? 8 : 0;
}

static int seccomp(void)
{
	struct sock_filter code[] = {
		BPF_STMT(BPF_LD | BPF_W | BPF_ABS, offsetof(struct seccomp_data, nr)),
		BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_mkdirat, 0, 1),
		BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ERRNO | ENOTTY),
		BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, SYS_sethostname, 0, 1),
		BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_KILL_PROCESS),
		BPF_STMT(BPF_RET | BPF_K, SECCOMP_RET_ALLOW),
	};
	struct sock_fprog filter = { sizeof(code) / sizeof(code[0]), code };

	prctl(PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
	if (prctl(PR_SET_SECCOMP, SECCOMP_MODE_FILTER, &filter))
		return 1;
	if (syscall(SYS_mkdirat, AT_FDCWD, "/tmp/sandbox/new", 0700) != -1 || errno != ENOTTY)
		return 2;
	if (getpid() <= 1)
		return 3;
	syscall(SYS_sethostname, "x", 0);
	return 4;	/* still alive */
}

static int put(const char *file, const char *text)
{
	char path[200];
	snprintf(path, sizeof(path), GROUP "/%s", file);
	int f = open(path, O_WRONLY), bad = f < 0 || write(f, text, strlen(text)) < 0;
	if (f >= 0)
		close(f);
	return bad;
}

static int memory(void)
{
	if (put("cgroup.procs", "0"))
		return 1;
	for (int mb = 0; mb < 64; mb++) {
		volatile char *p = malloc(1 << 20);	/* or the compiler leaves all this out */
		if (!p)
			return 2;
		for (int i = 0; i < 1 << 20; i += 4096)
			p[i] = 1;
	}
	return 3;	/* nobody stopped it */
}

static int processes(void)
{
	int count = 0;
	if (put("cgroup.procs", "0"))
		return 1;
	for (pid_t pid; count < 50 && (pid = fork()) >= 0; count++)
		if (!pid) {
			sleep(2);
			_exit(0);
		}
	return count == 9 && errno == EAGAIN ? 0 : 2;	/* ten with this one */
}

static int processor(void)
{
	struct timespec used, from, now;

	if (put("cgroup.procs", "0"))
		return 1;
	clock_gettime(CLOCK_MONOTONIC, &from);
	do
		clock_gettime(CLOCK_MONOTONIC, &now);
	while (now.tv_sec - from.tv_sec < 3);
	clock_gettime(CLOCK_PROCESS_CPUTIME_ID, &used);
	double seconds = used.tv_sec + used.tv_nsec / 1e9;
	return seconds > 0.3 && seconds < 1.2 ? 0 : 2;	/* a fifth of 3 seconds is 0.6 */
}

static int first_process(void)
{
	return getpid() != 1;
}

static int namespaces(void)
{
	if (!can_listen(4712))
		return 1;
	if (unshare(CLONE_NEWPID | CLONE_NEWNET | CLONE_NEWNS | CLONE_NEWIPC | CLONE_NEWUTS | CLONE_NEWCGROUP))
		return 2;
	struct sockaddr_in to = { .sin_family = AF_INET, .sin_port = htons(1), .sin_addr.s_addr = htonl(0x0ad54d02) };
	if (!connect(socket(AF_INET, SOCK_STREAM, 0), (struct sockaddr *)&to, sizeof(to)) || errno != ENETUNREACH)
		return 3;
	return apart(first_process) ? 4 : 0;
}

static int new_user(void)
{
	return unshare(CLONE_NEWUSER) ? errno : 0;
}

static void make(const char *path)
{
	int f = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0600);
	if (f < 0 || write(f, "hello", 5) != 5)
		perror(path);
	close(f);
}

int main(void)
{
	int status;

	mkdir("/tmp/sandbox", 0700);
	mkdir("/tmp/sandbox/open", 0700);
	mkdir("/tmp/sandbox/shut", 0700);
	make("/tmp/sandbox/open/file");
	make("/tmp/sandbox/shut/file");

	printf("Landlock version %ld\n", syscall(SYS_landlock_create_ruleset, NULL, 0, LANDLOCK_CREATE_RULESET_VERSION));
	status = apart(landlock);
	result(!status, "Landlock: reads the allowed folder, nothing else, and can't write or open a port");
	if (status)
		printf("     step %d\n", WEXITSTATUS(status));
	status = apart(seccomp);
	result(WIFSIGNALED(status) && WTERMSIG(status) == SIGSYS, "seccomp: one call refused, another one ends the program");

	rmdir(GROUP);
	if (mkdir(GROUP, 0700))
		perror(GROUP);
	result(!put("memory.max", "33554432") && !put("pids.max", "10") && !put("cpu.max", "20000 100000"),
	       "control groups: limits set");
	status = apart(memory);
	result(WIFSIGNALED(status) && WTERMSIG(status) == SIGKILL, "memory: ended at 32 MB, of 64 it wanted");
	status = apart(processor);
	result(!status, "processor: got a fifth of one core");
	status = apart(processes);
	result(!status, "processes: ten and no more");
	sleep(3);
	rmdir(GROUP);

	status = apart(namespaces);
	result(!status, "namespaces: is process 1, and has no network");
	status = apart(new_user);
	printf("     a user namespace: %s\n", status ? strerror(WEXITSTATUS(status)) : "allowed");

	unlink("/tmp/sandbox/open/file");
	unlink("/tmp/sandbox/shut/file");
	rmdir("/tmp/sandbox/open");
	rmdir("/tmp/sandbox/shut");
	rmdir("/tmp/sandbox");
	return failed;
}
