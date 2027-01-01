/*
 * Show the level of one of the phone's pins, with the pull-up resistor on.
 *
 * Usage: readpin PIN     for example 3, where the SD card's detect switch belongs
 *
 * Use it for pins that nothing else uses: it turns the pin into an input.
 */
#include <fcntl.h>
#include <linux/gpio.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/ioctl.h>
#include <unistd.h>

int main(int argc, char **argv)
{
	struct gpio_v2_line_request request = { .num_lines = 1, .consumer = "readpin" };
	struct gpio_v2_line_values values = { .mask = 1 };
	int chip = open("/dev/gpiochip0", O_RDONLY);

	if (argc != 2) {
		fprintf(stderr, "usage: readpin PIN\n");
		return 1;
	}
	request.offsets[0] = atoi(argv[1]);
	request.config.flags = GPIO_V2_LINE_FLAG_INPUT | GPIO_V2_LINE_FLAG_BIAS_PULL_UP;
	if (chip < 0 || ioctl(chip, GPIO_V2_GET_LINE_IOCTL, &request) < 0) {
		perror("readpin");
		return 1;
	}
	usleep(20000); /* let the level settle */
	if (ioctl(request.fd, GPIO_V2_LINE_GET_VALUES_IOCTL, &values) < 0) {
		perror("readpin");
		return 1;
	}
	printf("%d\n", (int)(values.bits & 1));
	return 0;
}
