/*
 * image.c
 *
 * Opens image files for the MSVC build and keeps everything else out: disks,
 * volumes and other devices are refused before anything is read or written.
 *
 * This program is free software; you can redistribute it and/or modify
 * it under the terms of the GNU General Public License version 2 as
 * published by the Free Software Foundation.
 */
#include <errno.h>
#include <fcntl.h>
#include <io.h>
#include <windows.h>
#include <winioctl.h>
#undef min
#undef max
#include <f2fs_fs.h>

static bool is_separator(char c)
{
	return c == '\\' || c == '/';
}

static bool is_drive(const char *path)
{
	return ((path[0] >= 'A' && path[0] <= 'Z') ||
		(path[0] >= 'a' && path[0] <= 'z')) && path[1] == ':';
}

/*
 * Tell from the name alone, without opening it, whether a path belongs to a
 * device. In the \\.\ and \\?\ namespaces only \\?\C:\file and
 * \\?\UNC\server\share\file can be files.
 */
int f2fs_names_device(const char *path)
{
	const char *name;

	if (is_drive(path) && !path[2])
		return true;
	if (is_separator(path[0]) && !strncmp(path + 1, "??", 2) &&
			is_separator(path[3]))
		return true;
	if (!is_separator(path[0]) || !is_separator(path[1]) ||
			(path[2] != '.' && path[2] != '?') ||
			!is_separator(path[3]))
		return false;

	name = path + 4;
	if (path[2] == '?') {
		if (is_drive(name) && is_separator(name[2]) && name[3])
			return false;
		if (!_strnicmp(name, "UNC", 3) && is_separator(name[3]))
			return false;
	}
	return true;
}

/*
 * A link or a reserved name such as NUL can still lead to a device, so look
 * at what was opened too. Disks and volumes have a device number, and only
 * a file has a path below the root of its volume.
 */
static bool is_regular_file(HANDLE file)
{
	FILE_STANDARD_INFO info;
	STORAGE_DEVICE_NUMBER number;
	WCHAR name[4];
	DWORD size;

	if (GetFileType(file) != FILE_TYPE_DISK)
		return false;
	if (DeviceIoControl(file, IOCTL_STORAGE_GET_DEVICE_NUMBER, NULL, 0,
				&number, sizeof(number), &size, NULL))
		return false;
	if (!GetFileInformationByHandleEx(file, FileStandardInfo, &info,
				sizeof(info)) || info.Directory)
		return false;
	/* The length when it does not fit, which it only does for a root. */
	size = GetFinalPathNameByHandleW(file, name, ARRAYSIZE(name),
			FILE_NAME_OPENED | VOLUME_NAME_NONE);
	return size > 1;
}

/*
 * Open an image, or report why not and return a negative errno. Nobody else
 * may have it open for writing meanwhile, which takes the place of the mount
 * check of Linux.
 */
static int open_image(const char *path, DWORD access, HANDLE *image)
{
	HANDLE probe;
	DWORD error;

	if (f2fs_names_device(path))
		goto refuse;

	/* Look at it before asking for any access to its data. */
	probe = CreateFileA(path, FILE_READ_ATTRIBUTES,
			FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
			NULL, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS, NULL);
	if (probe == INVALID_HANDLE_VALUE) {
		error = GetLastError();
		goto failed;
	}
	if (!is_regular_file(probe)) {
		CloseHandle(probe);
		goto refuse;
	}

	/* The same file again, whatever the path leads to by now. */
	*image = ReOpenFile(probe, access, FILE_SHARE_READ, 0);
	error = GetLastError();
	CloseHandle(probe);
	if (*image != INVALID_HANDLE_VALUE)
		return 0;
failed:
	switch (error) {
	case ERROR_SHARING_VIOLATION:
		MSG(0, "\tError: %s is in use by another program!\n", path);
		return -EBUSY;
	case ERROR_ACCESS_DENIED:
	case ERROR_WRITE_PROTECT:
		return -EACCES;
	case ERROR_FILE_NOT_FOUND:
	case ERROR_PATH_NOT_FOUND:
		return -ENOENT;
	default:
		MSG(0, "\tError: Cannot open %s (Windows error %lu)\n", path,
				error);
		return -EIO;
	}
refuse:
	MSG(0, "\tError: %s is not a regular file. Only image files are "
			"supported on Windows.\n", path);
	return -EBUSY;
}

/*
 * Linux looks for mounts here. -EBUSY makes both tools stop without another
 * message.
 */
int f2fs_dev_is_umounted(char *path)
{
	HANDLE image;
	int ret;

	/* get_device_info() reports that this mode is not supported. */
	if (c.sparse_mode)
		return 0;

	ret = open_image(path, GENERIC_READ, &image);
	if (!ret) {
		CloseHandle(image);
		return 0;
	}
	if (ret == -EBUSY)
		return ret;
	MSG(0, "Info: stat failed errno:%d\n", -ret);
	return -1;
}

int get_device_info(int i)
{
	struct device_info *dev = c.devices + i;
	LARGE_INTEGER size;
	HANDLE image;
	int flags = _O_RDWR;
	bool reads;
	int ret;

	if (c.sparse_mode)
		return f2fs_init_sparse_file();

	/*
	 * Whoever only looks at an image must not change it. The original updates
	 * the superblocks even then if there is something to correct in them.
	 */
	if (c.func == DUMP || (c.func == LABEL && !c.vol_label))
		c.dry_run = 1;
	reads = c.dry_run && c.func != FSCK;
	ret = reads ? -EACCES : open_image(dev->path,
			GENERIC_READ | GENERIC_WRITE, &image);
	/* A check that repairs nothing can do with a read-only file. */
	if (reads || (ret == -EACCES && c.func == FSCK && !c.fix_on &&
				!c.auto_fix)) {
		flags = _O_RDONLY;
		ret = open_image(dev->path, GENERIC_READ, &image);
	}
	if (ret || !GetFileSizeEx(image, &size)) {
		MSG(0, "\tError: Failed to open the device!\n");
		return -1;
	}
	dev->fd = _open_osfhandle((intptr_t)image, flags | _O_BINARY);
	if (dev->fd < 0) {
		CloseHandle(image);
		MSG(0, "\tError: Failed to open the device!\n");
		return -1;
	}

	dev->total_sectors = size.QuadPart / dev->sector_size;
	if (!c.sector_size) {
		c.sector_size = dev->sector_size;
		c.sectors_per_blk = F2FS_BLKSIZE / c.sector_size;
	}

	/* adjust wanted_total_sectors */
	if (c.wanted_total_sectors != -1) {
		MSG(0, "Info: wanted sectors = %"PRIu64" (in %"PRIu64" bytes)\n",
				c.wanted_total_sectors, c.wanted_sector_size);
		if (c.wanted_sector_size == -1) {
			c.wanted_sector_size = dev->sector_size;
		} else if (dev->sector_size != c.wanted_sector_size) {
			c.wanted_total_sectors *= c.wanted_sector_size;
			c.wanted_total_sectors /= dev->sector_size;
		}
	}

	c.total_sectors += dev->total_sectors;
	return 0;
}

/*
 * Discard an image, which must read back as zeros like after punching a hole
 * on Linux. NTFS frees the space when the file is sparse.
 */
int f2fs_zero_image(int fd, uint64_t bytes)
{
	FILE_ZERO_DATA_INFORMATION range;
	DWORD size;

	range.FileOffset.QuadPart = 0;
	range.BeyondFinalZero.QuadPart = bytes;
	return DeviceIoControl((HANDLE)_get_osfhandle(fd), FSCTL_SET_ZERO_DATA,
			&range, sizeof(range), NULL, 0, &size, NULL) ? 0 : -1;
}
