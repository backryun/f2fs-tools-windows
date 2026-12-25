/*
 * compat.c
 *
 * POSIX and glibc functions that the MSVC build needs, and its main().
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#include <errno.h>
#include <io.h>
#include <windows.h>
#include <bcrypt.h>
#undef uuid_t
#include <uuid/uuid.h>

/* One ReadFile() or WriteFile() call takes a 32-bit length. */
#define MAX_IO_SIZE (1u << 30)

static int set_errno(DWORD error)
{
	switch (error) {
	case ERROR_ACCESS_DENIED:
	case ERROR_WRITE_PROTECT:
		errno = EACCES;
		break;
	case ERROR_INVALID_HANDLE:
		errno = EBADF;
		break;
	case ERROR_DISK_FULL:
	case ERROR_HANDLE_DISK_FULL:
		errno = ENOSPC;
		break;
	default:
		errno = EIO;
	}
	return -1;
}

static HANDLE fd_handle(int fd)
{
	/* The CRT ends the program when it is given a negative descriptor. */
	return fd < 0 ? INVALID_HANDLE_VALUE : (HANDLE)_get_osfhandle(fd);
}

static OVERLAPPED io_position(off_t offset)
{
	OVERLAPPED position = { 0 };

	position.Offset = (DWORD)offset;
	position.OffsetHigh = (DWORD)(offset >> 32);
	return position;
}

/*
 * Unlike the POSIX functions, these two move the file position. Nothing in
 * mkfs or fsck depends on it.
 */
ssize_t pread(int fd, void *buf, size_t count, off_t offset)
{
	HANDLE file = fd_handle(fd);
	size_t done = 0;

	while (done < count) {
		OVERLAPPED position = io_position(offset + done);
		DWORD size = (DWORD)min(count - done, MAX_IO_SIZE);
		DWORD got = 0;

		if (!ReadFile(file, (char *)buf + done, size, &got, &position)) {
			DWORD error = GetLastError();

			if (error == ERROR_HANDLE_EOF)
				break;
			return set_errno(error);
		}
		if (!got)
			break;
		done += got;
	}
	return done;
}

ssize_t pwrite(int fd, const void *buf, size_t count, off_t offset)
{
	HANDLE file = fd_handle(fd);
	size_t done = 0;

	while (done < count) {
		OVERLAPPED position = io_position(offset + done);
		DWORD size = (DWORD)min(count - done, MAX_IO_SIZE);
		DWORD put = 0;

		if (!WriteFile(file, (const char *)buf + done, size, &put,
					&position))
			return set_errno(GetLastError());
		if (!put)
			return set_errno(ERROR_DISK_FULL);
		done += put;
	}
	return done;
}

int fsync(int fd)
{
	return FlushFileBuffers(fd_handle(fd)) ? 0 : set_errno(GetLastError());
}

int close(int fd)
{
	if (fd < 0) {
		errno = EBADF;
		return -1;
	}
	return _close(fd);
}

ssize_t read(int fd, void *buf, size_t count)
{
	return _read(fd, buf, (unsigned int)min(count, MAX_IO_SIZE));
}

ssize_t write(int fd, const void *buf, size_t count)
{
	return _write(fd, buf, (unsigned int)min(count, MAX_IO_SIZE));
}

int asprintf(char **out, const char *format, ...)
{
	va_list args;
	int len;

	va_start(args, format);
	len = _vscprintf(format, args);
	va_end(args);
	if (len < 0)
		return -1;
	*out = malloc((size_t)len + 1);
	if (!*out)
		return -1;
	va_start(args, format);
	vsnprintf(*out, (size_t)len + 1, format, args);
	va_end(args);
	return len;
}

/* A binary tree. The result points to the key in its node, as the first member. */
struct tree_node {
	const void *key;
	struct tree_node *left, *right;
};

void *tsearch(const void *key, void **root,
		int (*compare)(const void *, const void *))
{
	struct tree_node **node = (struct tree_node **)root;

	while (*node) {
		int order = compare(key, (*node)->key);

		if (!order)
			return *node;
		node = order < 0 ? &(*node)->left : &(*node)->right;
	}
	*node = calloc(1, sizeof(**node));
	if (*node)
		(*node)->key = key;
	return *node;
}

int clock_gettime(int clock, struct timespec *now)
{
	LARGE_INTEGER ticks, frequency;

	if (clock != CLOCK_BOOTTIME) {
		errno = EINVAL;
		return -1;
	}
	QueryPerformanceCounter(&ticks);
	QueryPerformanceFrequency(&frequency);
	now->tv_sec = ticks.QuadPart / frequency.QuadPart;
	now->tv_nsec = (long)(ticks.QuadPart % frequency.QuadPart *
			1000000000 / frequency.QuadPart);
	return 0;
}

/*
 * The additive feedback generator behind glibc's rand():
 * r[i] = r[i - 3] + r[i - 31], seeded with a Lehmer sequence, after dropping
 * the first 310 values.
 */
static uint32_t rand_state[31];
static unsigned int rand_index;

void f2fs_srand(unsigned int seed)
{
	int64_t word = (int32_t)(seed ? seed : 1);
	int i;

	for (i = 0; i < 31; i++) {
		rand_state[i] = (uint32_t)word;
		word = 16807 * (int64_t)(int32_t)rand_state[i] % 2147483647;
		if (word < 0)
			word += 2147483647;
	}
	/* The recurrence starts with r[31..33] equal to r[0..2]. */
	rand_index = 3;
	for (i = 0; i < 310; i++)
		f2fs_rand();
}

int f2fs_rand(void)
{
	uint32_t *word = &rand_state[rand_index % 31];

	*word += rand_state[(rand_index + 28) % 31];
	rand_index = (rand_index + 1) % 31;
	return *word >> 1;
}

void uuid_generate(uuid_t out)
{
	if (BCryptGenRandom(NULL, out, sizeof(uuid_t),
				BCRYPT_USE_SYSTEM_PREFERRED_RNG)) {
		fprintf(stderr, "Cannot get random bytes for a UUID.\n");
		exit(1);
	}
	out[6] = (out[6] & 0x0f) | 0x40;	/* version 4, random */
	out[8] = (out[8] & 0x3f) | 0x80;	/* RFC 9562 variant */
}

static int hex_digit(char digit)
{
	if (digit >= '0' && digit <= '9')
		return digit - '0';
	digit |= 0x20;
	if (digit >= 'a' && digit <= 'f')
		return digit - 'a' + 10;
	return -1;
}

int uuid_parse(const char *in, uuid_t out)
{
	uuid_t value;
	int i, n = 0;

	if (strlen(in) != 36)
		return -1;
	for (i = 0; i < 36; i++) {
		int high, low;

		if (i == 8 || i == 13 || i == 18 || i == 23) {
			if (in[i] != '-')
				return -1;
			continue;
		}
		high = hex_digit(in[i++]);
		low = hex_digit(in[i]);
		if (high < 0 || low < 0)
			return -1;
		value[n++] = (unsigned char)(high << 4 | low);
	}
	memcpy(out, value, sizeof(value));
	return 0;
}

void uuid_unparse(const uuid_t uu, char *out)
{
	int i;

	for (i = 0; i < 16; i++) {
		if (i == 4 || i == 6 || i == 8 || i == 10)
			*out++ = '-';
		out += sprintf(out, "%02x", uu[i]);
	}
}

char *f2fs_program_name(const char *path)
{
	const char *name = path;
	char *copy;
	size_t len;

	for (; *path; path++)
		if (*path == '/' || *path == '\\' || *path == ':')
			name = path + 1;
	copy = _strdup(name);
	if (!copy)
		exit(1);
	_strlwr(copy);
	len = strlen(copy);
	if (len > 4 && !strcmp(copy + len - 4, ".exe"))
		copy[len - 4] = '\0';
	return copy;
}

static UINT console_codepage;

static void restore_console(void)
{
	SetConsoleOutputCP(console_codepage);
}

#undef main
int main(int argc, char *argv[])
{
	DWORD mode;

	/*
	 * The manifest makes argv UTF-8, the encoding of volume labels, so
	 * show them in the same encoding.
	 */
	if (GetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), &mode)) {
		console_codepage = GetConsoleOutputCP();
		if (console_codepage != CP_UTF8 &&
				SetConsoleOutputCP(CP_UTF8))
			atexit(restore_console);
	}
	exit(f2fs_main(argc, argv));
}
