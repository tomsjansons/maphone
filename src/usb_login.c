/*
 * Wait for connections from one network interface only, then hand them to a program.
 *
 *   usb_login IFACE ADDRESS PORT PEER PROGRAM [ARGS...]
 *
 * Only the host with address PEER can connect. PROGRAM gets the listening socket as standard input, as from inetd's "wait" mode.
 *
 * Listening on the interface's address is not enough: Linux accepts packets for any of its
 * addresses on every interface, so someone on the same Wi-Fi could still connect. And the
 * laptop may forward connections from its own network, hence PEER.
 */
#include <arpa/inet.h>
#include <linux/filter.h>
#include <netinet/in.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/socket.h>
#include <unistd.h>

static void check(int result, const char *what)
{
	if (result < 0) {
		perror(what);
		sleep(5); /* init starts us again at once */
		exit(1);
	}
}

int main(int argc, char **argv)
{
	int s, on = 1;
	struct sockaddr_in addr = { .sin_family = AF_INET };
	struct in_addr peer;

	if (argc < 6 || inet_pton(AF_INET, argv[2], &addr.sin_addr) != 1 ||
	    inet_pton(AF_INET, argv[4], &peer) != 1) {
		fprintf(stderr, "usage: usb_login IFACE ADDRESS PORT PEER PROGRAM [ARGS...]\n");
		return 1;
	}
	addr.sin_port = htons(atoi(argv[3]));

	check(s = socket(AF_INET, SOCK_STREAM, 0), "socket");
	check(setsockopt(s, SOL_SOCKET, SO_REUSEADDR, &on, sizeof(on)), "SO_REUSEADDR");
	/* Only packets that arrive on this interface. */
	check(setsockopt(s, SOL_SOCKET, SO_BINDTODEVICE, argv[1], strlen(argv[1]) + 1), argv[1]);
	/* Of those, only packets whose sender, at byte 12 of the IP header, is PEER. */
	struct sock_filter code[] = {
		BPF_STMT(BPF_LD | BPF_W | BPF_ABS, SKF_NET_OFF + 12),
		BPF_JUMP(BPF_JMP | BPF_JEQ | BPF_K, ntohl(peer.s_addr), 0, 1),
		BPF_STMT(BPF_RET | BPF_K, 0xffffffff),
		BPF_STMT(BPF_RET | BPF_K, 0),
	};
	struct sock_fprog filter = { sizeof(code) / sizeof(code[0]), code };
	check(setsockopt(s, SOL_SOCKET, SO_ATTACH_FILTER, &filter, sizeof(filter)), "SO_ATTACH_FILTER");
	check(bind(s, (struct sockaddr *)&addr, sizeof(addr)), argv[2]);
	check(listen(s, 5), "listen");

	check(dup2(s, 0), "dup2");
	if (s != 0)
		close(s);
	execvp(argv[5], argv + 5);
	check(-1, argv[5]);
}
