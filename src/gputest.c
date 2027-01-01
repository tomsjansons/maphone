/*
 * Draws with the graphics chip into memory, and compares every pixel with what the
 * processor works out for the same picture.
 *
 * Usage: gputest [SECONDS]
 *        gputest speed [SECONDS]
 *        gputest memory
 *
 * Without SECONDS each picture is drawn once. With it, they are drawn and checked over
 * and over. "speed" keeps the chip busy instead, without checking, and says how many
 * pictures a second it can draw. "memory" fills nearly all free memory with pictures, and
 * then has the chip read each of them back.
 *
 * Ends with an error if the driver isn't Mesa's for the Mali, or if a pixel is wrong. Only
 * where colours are blended may they be 1 of 255 off, from rounding.
 */
#include <EGL/egl.h>
#include <EGL/eglext.h>
#include <GLES2/gl2.h>
#include <GLES2/gl2ext.h>
#include <math.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define SIZE 512
#define TEX 64

static unsigned char picture[SIZE * SIZE * 4], texture[TEX * TEX * 4];
static GLuint program, colour_buffer;
static unsigned int seed = 1;

static void die(const char *what)
{
	fprintf(stderr, "gputest: %s failed (EGL %#x, GL %#x)\n", what, eglGetError(), glGetError());
	exit(1);
}

static double now(void)
{
	struct timespec t;
	clock_gettime(CLOCK_MONOTONIC, &t);
	return t.tv_sec + t.tv_nsec / 1e9;
}

static unsigned int number(void)
{
	seed = seed * 1103515245 + 12345;
	return seed >> 16;
}

static GLuint shader(GLenum kind, const char *source)
{
	GLuint s = glCreateShader(kind);
	GLint ok;
	glShaderSource(s, 1, &source, NULL);
	glCompileShader(s);
	glGetShaderiv(s, GL_COMPILE_STATUS, &ok);
	if (!ok)
		die("compiling a shader");
	return s;
}

static void build(void)
{
	GLint ok;
	program = glCreateProgram();
	glAttachShader(program, shader(GL_VERTEX_SHADER,
		"attribute vec3 place; attribute vec4 colour; attribute vec2 spot;"
		"varying vec4 c; varying vec2 t;"
		"void main() { gl_Position = vec4(place, 1.0); c = colour; t = spot; }"));
	glAttachShader(program, shader(GL_FRAGMENT_SHADER,
		"precision mediump float; varying vec4 c; varying vec2 t;"
		"uniform sampler2D s; uniform float textured;"
		"void main() { gl_FragColor = textured > 0.5 ? texture2D(s, t) : c; }"));
	glBindAttribLocation(program, 0, "place");
	glBindAttribLocation(program, 1, "colour");
	glBindAttribLocation(program, 2, "spot");
	glLinkProgram(program);
	glGetProgramiv(program, GL_LINK_STATUS, &ok);
	if (!ok)
		die("linking the shaders");
	glUseProgram(program);
	for (int i = 0; i < 3; i++)
		glEnableVertexAttribArray(i);
}

/* A rectangle in pixels at depth z. Four colours, for the corners. */
static void rectangle(int x0, int y0, int x1, int y1, float z, const float *colours)
{
	float l = x0 * 2.0f / SIZE - 1, r = x1 * 2.0f / SIZE - 1;
	float b = y0 * 2.0f / SIZE - 1, t = y1 * 2.0f / SIZE - 1;
	float place[] = { l, b, z, r, b, z, l, t, z, r, t, z };
	static const float spot[] = { 0, 0, 1, 0, 0, 1, 1, 1 };

	glVertexAttribPointer(0, 3, GL_FLOAT, GL_FALSE, 0, place);
	glVertexAttribPointer(1, 4, GL_FLOAT, GL_FALSE, 0, colours);
	glVertexAttribPointer(2, 2, GL_FLOAT, GL_FALSE, 0, spot);
	glDrawArrays(GL_TRIANGLE_STRIP, 0, 4);
}

static void flat(float *c, int r, int g, int b, int a)
{
	for (int i = 0; i < 4; i++) {
		c[4 * i] = r / 255.0f;
		c[4 * i + 1] = g / 255.0f;
		c[4 * i + 2] = b / 255.0f;
		c[4 * i + 3] = a / 255.0f;
	}
}

/* Read the picture and compare. "want" fills in the right colour of one pixel. */
static long check(const char *name, int tolerance, void (*want)(int x, int y, int *rgb), int say)
{
	long wrong = 0;
	int worst = 0;

	glReadPixels(0, 0, SIZE, SIZE, GL_RGBA, GL_UNSIGNED_BYTE, picture);
	if (glGetError())
		die(name);
	for (int y = 0; y < SIZE; y++)
		for (int x = 0; x < SIZE; x++) {
			unsigned char *p = picture + 4 * (y * SIZE + x);
			int rgb[3], bad = 0;
			want(x, y, rgb);
			for (int i = 0; i < 3; i++) {
				int off = abs(p[i] - rgb[i]);
				if (off > worst)
					worst = off;
				bad |= off > tolerance;
			}
			if (bad && !wrong++)
				printf("  %s: first wrong pixel %d,%d is %d,%d,%d, should be %d,%d,%d\n", name,
				       x, y, p[0], p[1], p[2], rgb[0], rgb[1], rgb[2]);
		}
	if (say || wrong)
		printf("%-10s %d pixels, %ld wrong, largest difference %d of 255, allowed %d\n", name,
		       SIZE * SIZE, wrong, worst, tolerance);
	return wrong;
}

/* 1: 200 rectangles of one colour each, every one nearer or further than the others */
#define PIECES 200
static struct { int x0, y0, x1, y1, z, rgb[3]; } pieces[PIECES];
static int top[SIZE][SIZE];

static void want_pieces(int x, int y, int *rgb)
{
	int i = top[y][x];
	for (int k = 0; k < 3; k++)
		rgb[k] = i < 0 ? 40 : pieces[i].rgb[k];
}

static long test_pieces(int say)
{
	float c[16];

	memset(top, -1, sizeof(top));
	glUniform1f(glGetUniformLocation(program, "textured"), 0);
	glClearColor(40 / 255.0f, 40 / 255.0f, 40 / 255.0f, 1);
	glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
	glEnable(GL_DEPTH_TEST);
	for (int i = 0; i < PIECES; i++) {
		pieces[i].x0 = number() % (SIZE - 1);
		pieces[i].y0 = number() % (SIZE - 1);
		pieces[i].x1 = pieces[i].x0 + 1 + number() % (SIZE - pieces[i].x0);
		pieces[i].y1 = pieces[i].y0 + 1 + number() % (SIZE - pieces[i].y0);
		pieces[i].z = (i * 77) % PIECES; /* each depth once */
		for (int k = 0; k < 3; k++)
			pieces[i].rgb[k] = number() & 255;
		for (int y = pieces[i].y0; y < pieces[i].y1; y++)
			for (int x = pieces[i].x0; x < pieces[i].x1; x++)
				if (top[y][x] < 0 || pieces[i].z < pieces[top[y][x]].z)
					top[y][x] = i;
		flat(c, pieces[i].rgb[0], pieces[i].rgb[1], pieces[i].rgb[2], 255);
		rectangle(pieces[i].x0, pieces[i].y0, pieces[i].x1, pieces[i].y1,
			  pieces[i].z / (float)PIECES, c);
	}
	glDisable(GL_DEPTH_TEST);
	return check("depth", 0, want_pieces, say);
}

/* 2: a texture of random colours, each drawn as 8x8 pixels */
static void want_texture(int x, int y, int *rgb)
{
	for (int k = 0; k < 3; k++)
		rgb[k] = texture[4 * ((y * TEX / SIZE) * TEX + x * TEX / SIZE) + k];
}

static long test_texture(int say)
{
	float c[16];

	for (int i = 0; i < TEX * TEX * 4; i++)
		texture[i] = number();
	glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, TEX, TEX, 0, GL_RGBA, GL_UNSIGNED_BYTE, texture);
	glUniform1f(glGetUniformLocation(program, "textured"), 1);
	flat(c, 0, 0, 0, 0);
	rectangle(0, 0, SIZE, SIZE, 0, c);
	return check("texture", 0, want_texture, say);
}

/* 3: colours that change smoothly, and over them a half transparent white square */
static void want_blend(int x, int y, int *rgb)
{
	float u = (x + 0.5f) / SIZE, v = (y + 0.5f) / SIZE;
	float c[3] = { u, v, 1 - u };
	for (int k = 0; k < 3; k++) {
		if (x >= 128 && x < 384 && y >= 128 && y < 384)
			c[k] = c[k] * 0.5f + 0.5f;
		rgb[k] = lrintf(c[k] * 255);
	}
}

static long test_blend(int say)
{
	static const float corners[] = { 0, 0, 1, 1, 1, 0, 0, 1, 0, 1, 1, 1, 1, 1, 0, 1 };
	float c[16];

	glUniform1f(glGetUniformLocation(program, "textured"), 0);
	rectangle(0, 0, SIZE, SIZE, 0, corners);
	glEnable(GL_BLEND);
	glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
	for (int i = 0; i < 16; i++)
		c[i] = i % 4 == 3 ? 0.5f : 1;
	rectangle(128, 128, 384, 384, 0, c);
	glDisable(GL_BLEND);
	return check("blend", 1, want_blend, say);
}

/* 4: pictures of 4 MB, until 250 MB are left. Each has a colour of its own per quarter. */
#define LARGE 1024
static int large;

static void quarter_colour(int i, int q, int *rgb)
{
	unsigned int h = (i * 4 + q + 1) * 2654435761u;
	for (int k = 0; k < 3; k++)
		rgb[k] = h >> (8 + 8 * k) & 255;
}

static void want_quarters(int x, int y, int *rgb)
{
	quarter_colour(large, (x >= SIZE / 2) + 2 * (y >= SIZE / 2), rgb);
}

static long test_memory(GLuint frame)
{
	static GLuint names[1024];
	long kilobytes = 0, wrong = 0;
	int count, rgb[3];
	char line[128];
	GLuint second;
	float c[16];
	FILE *f = fopen("/proc/meminfo", "r");

	while (f && fgets(line, sizeof(line), f))
		sscanf(line, "MemAvailable: %ld", &kilobytes);
	count = (kilobytes / 1024 - 250) / 4;
	if (count > 1024)
		count = 1024;
	if (count < 1)
		die("finding free memory");
	glGenTextures(count, names);
	glGenFramebuffers(1, &second);
	glBindFramebuffer(GL_FRAMEBUFFER, second);
	glViewport(0, 0, LARGE, LARGE);
	glUniform1f(glGetUniformLocation(program, "textured"), 0);
	for (int i = 0; i < count; i++) {
		glBindTexture(GL_TEXTURE_2D, names[i]);
		glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
		glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
		glTexImage2D(GL_TEXTURE_2D, 0, GL_RGBA, LARGE, LARGE, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
		glFramebufferTexture2D(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_TEXTURE_2D, names[i], 0);
		for (int q = 0; q < 4; q++) {
			int x = q % 2 * SIZE / 2, y = q / 2 * SIZE / 2;
			quarter_colour(i, q, rgb);
			flat(c, rgb[0], rgb[1], rgb[2], 255);
			rectangle(x, y, x + SIZE / 2, y + SIZE / 2, 0, c);
		}
		glFinish();
		if (glGetError())
			die("filling the memory");
	}
	printf("%d MB filled\n", count * 4);

	glBindFramebuffer(GL_FRAMEBUFFER, frame);
	glViewport(0, 0, SIZE, SIZE);
	glUniform1f(glGetUniformLocation(program, "textured"), 1);
	flat(c, 0, 0, 0, 0);
	for (large = 0; large < count; large++) {
		glBindTexture(GL_TEXTURE_2D, names[large]);
		rectangle(0, 0, SIZE, SIZE, 0, c);
		wrong += check("memory", 0, want_quarters, large == count - 1);
	}
	return wrong;
}

/* Ten half transparent layers as large as the phone's screen, as often as possible */
static void speed(double seconds)
{
	static const float corners[] = { 0, 0, 1, .5, 1, 0, 0, .5, 0, 1, 1, .5, 1, 1, 0, .5 };
	double start = now(), last = start, t;
	long since = 0;

	glRenderbufferStorage(GL_RENDERBUFFER, GL_DEPTH_COMPONENT16, 540, 1132);
	glBindRenderbuffer(GL_RENDERBUFFER, colour_buffer);
	glRenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8_OES, 540, 1132);
	glViewport(0, 0, 540, 1132);
	glUniform1f(glGetUniformLocation(program, "textured"), 0);
	glEnable(GL_BLEND);
	glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
	do {
		glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
		for (int i = 0; i < 10; i++)
			rectangle(0, 0, SIZE, SIZE, 0, corners);
		glFinish();
		since++;
		t = now();
		if (t - last >= 2 || t - start >= seconds) {
			printf("%.1f pictures a second, %.0f million pixels\n", since / (t - last),
			       since / (t - last) * 10 * 540 * 1132 / 1e6);
			last = t;
			since = 0;
		}
	} while (t - start < seconds);
	if (glGetError())
		die("drawing");
}

int main(int argc, char **argv)
{
	static const EGLint want[] = { EGL_SURFACE_TYPE, 0, EGL_RENDERABLE_TYPE, EGL_OPENGL_ES2_BIT, EGL_NONE };
	static const EGLint version[] = { EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE };
	int fast = argc > 1 && !strcmp(argv[1], "speed"), fill = argc > 1 && !strcmp(argv[1], "memory");
	double seconds = argc > 1 + fast ? atof(argv[1 + fast]) : fast ? 10 : 0, start, last;
	GLuint frame, buffers[2], name;
	EGLDisplay display;
	EGLConfig config;
	EGLContext context;
	EGLint n;
	long wrong, count = 0;

	setvbuf(stdout, NULL, _IOLBF, 0);
	display = eglGetPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA, EGL_DEFAULT_DISPLAY, NULL);
	if (!display || !eglInitialize(display, NULL, NULL) || !eglBindAPI(EGL_OPENGL_ES_API))
		die("starting EGL");
	if (!eglChooseConfig(display, want, &config, 1, &n) || !n)
		die("choosing a format");
	context = eglCreateContext(display, config, EGL_NO_CONTEXT, version);
	if (!context || !eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, context))
		die("making a context");
	printf("%s, %s, %s\n", glGetString(GL_VENDOR), glGetString(GL_RENDERER), glGetString(GL_VERSION));
	if (!strstr((const char *)glGetString(GL_RENDERER), "Mali")) {
		fprintf(stderr, "gputest: this isn't the graphics chip\n");
		return 1;
	}

	glGenFramebuffers(1, &frame);
	glBindFramebuffer(GL_FRAMEBUFFER, frame);
	glGenRenderbuffers(2, buffers);
	colour_buffer = buffers[0];
	glBindRenderbuffer(GL_RENDERBUFFER, buffers[0]);
	glRenderbufferStorage(GL_RENDERBUFFER, GL_RGBA8_OES, SIZE, SIZE);
	glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, buffers[0]);
	glBindRenderbuffer(GL_RENDERBUFFER, buffers[1]);
	glRenderbufferStorage(GL_RENDERBUFFER, GL_DEPTH_COMPONENT16, SIZE, SIZE);
	glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_DEPTH_ATTACHMENT, GL_RENDERBUFFER, buffers[1]);
	if (glCheckFramebufferStatus(GL_FRAMEBUFFER) != GL_FRAMEBUFFER_COMPLETE)
		die("making a picture");
	glGenTextures(1, &name);
	glBindTexture(GL_TEXTURE_2D, name);
	glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST);
	glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST);
	glViewport(0, 0, SIZE, SIZE);
	glDisable(GL_DITHER);	/* it changes colours on purpose */
	build();

	if (fast) {
		speed(seconds);
		return 0;
	}
	if (fill) {
		wrong = test_memory(frame);
		printf(wrong ? "FAILED\n" : "all right\n");
		return !!wrong;
	}
	start = last = now();
	wrong = test_pieces(1) + test_texture(1) + test_blend(1);
	count = 3;
	while (!wrong && now() - start < seconds) {
		wrong = test_pieces(0) + test_texture(0) + test_blend(0);
		count += 3;
		if (now() - last > 10) {
			printf("%ld pictures checked, all right\n", count);
			last = now();
		}
	}
	if (count > 3)
		printf("%ld pictures in %.0f seconds\n", count, now() - start);
	printf(wrong ? "FAILED\n" : "all right\n");
	return !!wrong;
}
