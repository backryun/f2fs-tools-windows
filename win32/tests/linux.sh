#!/bin/bash
# Linux half of the comparisons, started by the .ps1 scripts next to it.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
#
# It runs in its own user and mount namespace, where the user is root (as
# mkfs and fsck make that user the owner of what they create) and
# /proc/version is empty (as mkfs copies it into the superblock, and Windows
# has none).
set -eu
if [ "${1:-}" != inside ]; then
	# Windows does not get back soon what WSL uses as file cache, so limit it.
	limit="systemd-run --user --scope --quiet --property=MemoryMax=2G"
	$limit true 2> /dev/null || limit=
	exec $limit unshare -rm bash "$0" inside "$@"
fi
shift
command=$1 tools=$2 shared=$3 jobs=$4
work=$(mktemp -d /var/tmp/f2fs-compare.XXXXXX)
trap 'rm -rf "/var/tmp/f2fs-compare.${work##*.}"' EXIT
mount --bind /dev/null /proc/version
export tools shared work

make_file() { # name=size[/fill]
	local name=${1%%=*} size=${1#*=} fill=
	case $size in */*) fill=${size#*/} size=${size%/*} ;; esac
	if [ -n "$fill" ]; then
		head -c "$size" /dev/zero | tr '\0' "\\$(printf %o "0x$fill")" > "$name"
	else
		truncate -s "$size" "$name"
	fi
}

# Direct reads, as large images would otherwise fill the memory of the host.
digest() { # file
	dd if="$1" bs=1M iflag=direct status=none | sha256sum | cut -d" " -f1
}

run_mkfs() { # one "name;files;arguments" line
	local name files args status=0 file
	IFS=';' read -r name files args <<< "$1"
	mkdir "$work/$name"
	cd "$work/$name"
	for file in ${files//,/ }; do make_file "$file"; done
	set -f
	"$tools/mkfs.f2fs" $args > "$shared/$name.linux.txt" 2>&1 < /dev/null || status=$?
	{
		echo "$status"
		for file in ${files//,/ }; do
			digest "${file%%=*}"
			rm "${file%%=*}"
		done
	} > "$shared/$name.linux"
}
export -f make_file digest run_mkfs

unpack() { # image
	case $1 in
	*.gz) gzip -dc "$1" ;;
	*.xz) xz -dc "$1" ;;
	*) cat "$1" ;;
	esac
}

apply_patch() { # image, patch with "offset octal-byte" or "offset zero-block" lines
	local offset byte
	while read -r offset byte; do
		if [ "$byte" = zero-block ]; then
			dd if=/dev/zero of="$1" bs=4096 count=1 seek=$((offset / 4096)) conv=notrunc status=none
		else
			printf "\\$byte" | dd of="$1" bs=1 seek="$offset" conv=notrunc status=none
		fi
	done < "$2"
}

# Let inject.f2fs break a copy of the image, and note what it changed. It
# updates checksums, so that fsck looks further than those.
run_inject() { # number, arguments
	local copy="$work/inject-$1"
	cp --sparse=always "$work/base.img" "$copy"
	"$tools/inject.f2fs" $2 "$copy" > /dev/null 2>&1 < /dev/null || true
	{ cmp -l "$work/base.img" "$copy" || true; } |
		awk '{ print $1 - 1, $3 }' > "$shared/inject-$1.patch"
	rm "$copy"
}

run_fsck() { # one "name;patch;arguments;answers" line
	local name patch args answers status expected start end now copy
	IFS=';' read -r name patch args answers <<< "$1"
	{ read -r status; read -r expected; read -r start; read -r end; } < "$shared/$name.windows"
	mkdir "$work/$name"
	cd "$work/$name"
	set -f
	# Repairs store the current time, so try the seconds of the other run.
	for ((now = start; now <= end; now++)); do
		cp --sparse=always "$work/base.img" img
		[ -z "$patch" ] || apply_patch img "$shared/$patch"
		status=0
		printf "$answers" | LD_PRELOAD="$clock" F2FS_TIME=$now timeout 60 \
			"$tools/fsck.f2fs" $args > "$shared/$name.linux.txt" 2>&1 || status=$?
		{ echo "$status"; digest img; } > "$shared/$name.linux"
		[ "$(tail -1 "$shared/$name.linux")" != "$expected" ] || break
	done
	rm img
}
# Everything below a folder, for the comparison with the Windows half: names as
# they are, ended by NUL bytes.
list_tree() { # folder, prefix of the lists
	(
		cd "$1"
		# sha256sum of some distributions changes names that are not UTF-8.
		mapfile -d '' names < <(find . -type f -print0)
		mapfile -t sums < <([ ${#names[@]} = 0 ] || printf '%s\0' "${names[@]}" |
			xargs -0 sha256sum -z | tr '\0' '\n' | grep -oaE '^\\?[0-9a-f]{64}')
		for i in "${!names[@]}"; do printf '%s  %s\0' "${sums[i]#\\}" "${names[i]}"; done > "$2.files"
		find . -type l -printf '%p\t%l\0' > "$2.links"
		find . -type d -printf '%p\0' > "$2.folders"
	)
}

run_tool() { # one "name;tool;arguments;answers;size" line
	local name tool args answers size status expected start end now
	IFS=';' read -r name tool args answers size <<< "$1"
	{ read -r status; read -r expected; read -r start; read -r end; } < "$shared/$name.windows"
	set -f
	for ((now = start; now <= end; now++)); do
		rm -rf "${work:?}/${name:?}"
		mkdir "$work/$name"
		cd "$work/$name"
		cp --sparse=always "$work/base.img" img
		[ -z "$size" ] || truncate -s "$size" img
		status=0
		printf "$answers" | LD_PRELOAD="$clock" F2FS_TIME=$now timeout 60 \
			"$tools/$tool" $args > "$shared/$name.linux.txt" 2>&1 || status=$?
		{ echo "$status"; digest img; } > "$shared/$name.linux"
		[ "$(tail -1 "$shared/$name.linux")" != "$expected" ] || break
	done
	rm img
	list_tree . "$shared/$name.linux"
}
# Load the folder into a new image, and hand over the image before and after.
prepare_sload() { # one "name;mkfs arguments;size;sload arguments" line
	local name format size args
	IFS=';' read -r name format size args <<< "$1"
	mkdir "$work/$name"
	cd "$work/$name"
	truncate -s "$size" empty
	"$tools/mkfs.f2fs" -q -f -r -T 1700000000 -U 01234567-89ab-cdef-0123-456789abcdef $format empty > /dev/null
	cp --sparse=always empty img
	"$tools/sload.f2fs" -P -f "$work/tree" img > /dev/null 2>&1 < /dev/null || true
	cp --sparse=always empty "$shared/$name.empty"
	cp --sparse=always img "$shared/$name.loaded"
}

# The same again, at the time of the Windows run
run_sload() { # as above
	local name format size args status expected start end now
	IFS=';' read -r name format size args <<< "$1"
	{ read -r status; read -r expected; read -r start; read -r end; } < "$shared/$name.windows"
	cd "$work/$name"
	for ((now = start; now <= end; now++)); do
		cp --sparse=always empty img
		status=0
		LD_PRELOAD="$clock" F2FS_TIME=$now "$tools/sload.f2fs" -P -T 1700000000 $args -f "$work/tree" img \
			> "$shared/$name.linux.txt" 2>&1 < /dev/null || status=$?
		{ echo "$status"; digest img; } > "$shared/$name.linux"
		[ "$(tail -1 "$shared/$name.linux")" != "$expected" ] || break
		cp --sparse=always img "$shared/$name.other"
	done
	rm img empty
}
export -f apply_patch run_inject run_fsck list_tree run_tool prepare_sload run_sload

case $command in
mkfs)
	tr '\n' '\0' < "$shared/cases" | xargs -0 -n1 -P"$jobs" bash -c 'run_mkfs "$1"' _
	;;
sload)
	seed=$5 clock=$6
	export clock
	perl "$(dirname "$0")/make-tree.pl" "$work/tree" "$seed"
	tr '\n' '\0' < "$shared/cases" | xargs -0 -n1 -P"$jobs" bash -c 'set -e; prepare_sload "$1"' _
	touch "$shared/prepared"
	until [ -e "$shared/loaded" ]; do sleep 0.2; done
	tr '\n' '\0' < "$shared/cases" | xargs -0 -n1 -P"$jobs" bash -c 'run_sload "$1"' _
	;;
tools)
	# As below, but the Windows half gets the image first.
	image=$5 clock=$6
	export clock
	unpack "$image" > "$work/full.img"
	cp --sparse=always "$work/full.img" "$work/base.img"
	rm "$work/full.img"
	cp "$work/base.img" "$shared/base.img"
	touch "$shared/prepared"
	until [ -e "$shared/cases" ]; do sleep 0.2; done
	tr '\n' '\0' < "$shared/cases" | xargs -0 -n1 -P"$jobs" bash -c 'run_tool "$1"' _
	;;
fsck)
	# Two steps, as the Windows run is in between.
	image=$5 clock=$6
	export clock
	unpack "$image" > "$work/full.img"
	cp --sparse=always "$work/full.img" "$work/base.img"
	rm "$work/full.img"
	cp "$work/base.img" "$shared/base.img"
	number=0
	while read -r arguments; do
		number=$((number + 1))
		printf '%s\0%s\0' "$number" "$arguments"
	done < "$shared/injections" | xargs -0 -r -n2 -P"$jobs" bash -c 'run_inject "$1" "$2"' _
	touch "$shared/prepared"
	until [ -e "$shared/cases" ]; do sleep 0.2; done
	tr '\n' '\0' < "$shared/cases" | xargs -0 -n1 -P"$jobs" bash -c 'run_fsck "$1"' _
	;;
*)
	echo "Unknown command $command" >&2
	exit 1
	;;
esac
