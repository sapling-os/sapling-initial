# Graft and `.graft` Files

Graft is the package manager for Sapling. It uses `.graft` files stored in a configurable location to fetch, build, and track the software installed on your system. Everything configurable about graft is tracked in `/usr/graft.toml`.
___

## Example `graft.toml`
```toml
[paths]
root = "/"
scion_directory = "/var/cache/graft/"
db_directory = "/var/cache/graft/db/"
pkg_cache_directory = "/var/cache/graft/pkgs/"

[defaults]
no_deps = false
force = false
quiet = false
```
> This example shows all configuration options, assigned to their defaults.
___

## The Graft CLI

Graft has seven primary commands:

| Command | Alias | Description |
| --------------- | --------------- | --------------- |
| avail   | a     | List general information about all uninstalled pacakges. |
| sync    | s     | Sync system packages against latest discovered versions. |
| build   | b     | Build a specific package, but don't install it.          |
| install | i     | Build and then install a specific package.               |
| remove  | r     | Remove a package and all newly-orphaned dependencies.    |
| query   | q     | List general information about all installed packages.   |
| inspect | in    | List detailed information about a graft package.         |
 
> [!NOTE]
> In the future, avail, query, and inspect will be merged into one command, `query`.

Other flags can be found with `graft --help`.

To get tab complete on graft commands, run `eval $(graft --completions <shell>)` (or equivalent). This provides completions on all flags, commands, and auto-fill for available package names.

> [!todo] Expand
> I'm too lazy to make this part detailed right now.

## `.graft` Files

Graft files contain four main parts.
1. metadata
2. dependencies
3. sources
4. build commands

These steps are further broken down.
- dependencies
    - deps
    - makedeps
    - boostrapdeps

We will use an example package based on the first glibc pass in the Linux From Scratch book.

```graft
@metadata
name: glibc-cross-toolchain
description: The C Standard Library for Linux
website: https://www.gnu.org/software/libc/
version: 2.44
license: GPL-3.0

@deps
linux-api-headers
gcc-hostbuild

@makedeps
binutils-hostbuild

@bootstrapdeps
[gcc-hostbuild]gcc-hostbuild-hostglibc

@source
index_url: https://ftp.gnu.org/gnu/libc/
index_match: glibc-{1}.{2}
source_url: https://ftpmirror.gnu.org/glibc/glibc-{1}.{2}.tar.xz
hash: auto

@source
source_url: file+https://www.linuxfromscratch.org/patches/lfs/13.1/glibc-fhs-1.patch

@source
source_url: file+https://www.linuxfromscratch.org/patches/lfs/13.1/glibc-2.44-upstream_fixes-1.patch

@prepare
if [ ! -e /lib64/ld-linux-x86-64.so.2 ] && [ -e /host/lib/ld-linux-x86-64.so.2 ]; then
  mkdir -p /lib64
  ln -sfv /host/lib/ld-linux-x86-64.so.2 /lib64/ld-linux-x86-64.so.2
fi

tar -xf glibc-$V.tar.xz
cd glibc-$V
patch -Np1 -i ../glibc-fhs-1.patch
patch -Np1 -i ../glibc-$V-upstream_fixes-1.patch

mkdir build
cd build
echo "rootsbindir=/usr/sbin" > configparms

@build
export M4=/host/bin/m4
../configure                             \
      --prefix=/usr                      \
      --host=x86_64-lfs-linux-gnu        \
      --build=$(../scripts/config.guess) \
      --disable-nscd                     \
      libc_cv_slibdir=/usr/lib           \
      --enable-kernel=5.10

make -j$(nproc)

@install
make DESTDIR=$GRAFT_DEST install
sed '/RTLDLIST=/s@/usr@@g' -i $GRAFT_DEST/usr/bin/ldd

install -d "$GRAFT_DEST/lib64"
ln -sfv ../usr/lib/ld-linux-x86-64.so.2 "$GRAFT_DEST/lib64/ld-linux-x86-64.so.2"
ln -sfv ../usr/lib/ld-linux-x86-64.so.2 "$GRAFT_DEST/lib64/ld-lsb-x86-64.so.3"
```


