#!/usr/bin/perl
# Makes a folder for compare-sload.ps1: make-tree.pl FOLDER SEED
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
use strict;
use warnings;

my ($top, $seed) = @ARGV;
my %taken;
srand($seed);

# Windows cannot have two names that only differ in case.
sub add_name {
	my ($folder, $name) = @_;
	return if $name eq '' || $name eq '.' || $name eq '..' || length($name) > 255;
	my $key = lc($name =~ s/[^ -~]/?/gr);
	return if $taken{"$folder/$key"}++;
	return "$folder/$name";
}


sub make_file {
	my ($folder, $name, $data) = @_;
	my $path = add_name($folder, $name) or return;
	open(my $file, '>:raw', $path) or die "$path: $!";
	print $file $data;
	close($file) or die "$path: $!";
	return $path;
}

sub make_folder {
	my ($folder, $name) = @_;
	my $path = add_name($folder, $name) or return;
	mkdir $path or die "$path: $!";
	return $path;
}

sub bytes { join '', map { chr int rand 256 } 1 .. $_[0] }

mkdir $top or die "$top: $!";
my @files;

# What Windows does not allow in names, or changes in them
my $odd = make_folder($top, 'odd');
push @files, make_file($odd, $_, "file $_\n") for
	'a:b', 'q?.txt', 'star*', '<x>', 'pipe|', '"quoted"', 'back\\slash', "tab\t", "line\nend", "\x01\x1f",
	'CON', 'nul.txt', 'com1', 'LPT9.log', 'aux ', 'CONIN$', 'console', 'dot.', 'dots..', 'space ', ' space', '...',
	"half\xf0\x9f", "\xff\xfe", "latin\xe9", "\xc0\xaf", "\xed\xa0\x80", "\xf4\x90\x80\x80",
	"icon\xef\x81\x81", "\xef\x80\xae", "x\xef\x80\xae", "x\xef\x80\xba", "\xef\x81\xa3on", "\xef\x81\x83ON.txt", "\xef\x80\xaf", "\xef\x82\x80",
	"com\xc2\xb9", "\xed\x95\x9c\xea\xb8\x80 \xec\x9d\xb4\xeb\xa6\x84.txt", "\xf0\x9f\x92\xbe", 'x' x 255,
	"\xed\x95\x9c" x 85, 'desktop.ini', '-dash', '%PATH%', 'a;b', '$recycle';

# Random bytes, and random pieces of all this
my $random = make_folder($top, 'random');
my @pieces = ('.', ' ', ':', '\\', 'con', 'a', "\xef\x80", "\xae", "\x80", "\xef", "\xed\x95\x9c", "\xf0", "\x9f", "\xf0\x9f\x92\xbe", "\x7f");
for (1 .. 300) {
	my $name = $_ % 2 ? join('', map { chr 1 + int rand 255 } 1 .. 1 + rand 20) :
		join('', map { $pieces[rand @pieces] } 1 .. 1 + rand 8);
	$name =~ tr{/}{_};
	push @files, make_file($random, $name, "$_\n");
}

# Sizes around the limits of inline data and blocks, and large files
my $sizes = make_folder($top, 'sizes');
push @files, make_file($sizes, $_, bytes($_)) for
	0, 1, 100, 3400 .. 3410, 3484 .. 3492, 3680 .. 3692, 4095, 4096, 4097, 15000, 16383, 16384, 16385, 100000, 5000000;

# Links, short, long, and to nowhere
my $links = make_folder($top, 'links');
my %targets = ('short' => '../odd/a:b', 'root' => '/etc/passwd', 'nowhere' => "no\\such\xfffile", 'dot' => '.',
	'long' => 'l' x 3000, 'longer' => 'm' x 4000);
for (sort keys %targets) {
	symlink $targets{$_}, add_name($links, $_) or die "$_: $!";
}

# Folders in folders, and one with many files
my $deep = $top;
$deep = make_folder($deep, "deep-$_-" . 'd' x 40) for 1 .. 60;
push @files, make_file($deep, 'end', "end\n");
my $many = make_folder($top, 'many');
push @files, make_file($many, sprintf('%s-%04d.%s', 'n' x rand(30), $_, (qw(txt jpg db mp4))[rand 4]), "$_\n") for 1 .. 1500;

chmod 0400 | int(rand(010000)) & 07377, $_ or die "$_: $!" for @files;
chmod 0711 | int(rand(01000)), $_ or die "$_: $!" for $odd, $random, $sizes, $links, $many;
