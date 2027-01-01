/*
 * Send one raw command to an eMMC, to test what the kernel lets through.
 *
 *   mmcraw DEVICE OPCODE ARGUMENT [r|w BLOCKS [SBC]]
 *
 * SBC is the argument of a CMD23 before it. What is written is all 0x5a.
 * Only kernels with "mediatek,write-userdata" at "log" or "test" take it. DANGEROUS on a
 * phone if the guard has a fault: aim only where nothing is lost.
 */
#include <errno.h>
#include <fcntl.h>
#include <linux/mmc/ioctl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/ioctl.h>

enum { R1 = 0x15, R1B = 0x1d, WITH_DATA = 0x20 };

int main(int argc, char **argv)
{
	struct mmc_ioc_multi_cmd *all = calloc(1, sizeof(*all) + 2 * sizeof(struct mmc_ioc_cmd));
	struct mmc_ioc_cmd cmd = { .flags = R1B };
	int fd, result;

	if (argc != 4 && argc != 6 && argc != 7) {
		fprintf(stderr, "usage: mmcraw DEVICE OPCODE ARGUMENT [r|w BLOCKS [SBC]]\n");
		return 2;
	}
	cmd.opcode = strtoul(argv[2], NULL, 0);
	cmd.arg = strtoul(argv[3], NULL, 0);
	if (argc > 4) {
		unsigned blocks = strtoul(argv[5], NULL, 0);
		char *data = malloc(blocks * 512 + 1);

		if (!data)
			return 2;
		memset(data, 0x5a, blocks * 512);
		cmd.write_flag = argv[4][0] == 'w';
		cmd.flags = R1 | WITH_DATA;
		cmd.blksz = 512;
		cmd.blocks = blocks;
		mmc_ioc_cmd_set_data(cmd, data);
	}
	fd = open(argv[1], O_RDWR);
	if (fd < 0)
		fd = open(argv[1], O_RDONLY);
	if (fd < 0) {
		perror(argv[1]);
		return 2;
	}
	if (argc == 7 && all) {
		all->num_of_cmds = 2;
		all->cmds[0] = (struct mmc_ioc_cmd){ .opcode = 23, .flags = R1, .arg = strtoul(argv[6], NULL, 0) };
		all->cmds[1] = cmd;
		result = ioctl(fd, MMC_IOC_MULTI_CMD, all);
		cmd = all->cmds[1];
	} else {
		result = ioctl(fd, MMC_IOC_CMD, &cmd);
	}
	if (result) {
		printf("CMD%u 0x%x: %s\n", cmd.opcode, cmd.arg, strerror(errno));
		return 1;
	}
	printf("CMD%u 0x%x: done, answer 0x%08x\n", cmd.opcode, cmd.arg, cmd.response[0]);
	return 0;
}
