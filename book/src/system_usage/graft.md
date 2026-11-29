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


## `.graft` Files

Graft files contain four main parts.
1. metadata
2. dependencies
3. sources
4. build commands
> [!NOTE]
> All sections *can* come in any order, but it is reccomended to follow a consistent order to make your .graft file easier to read.
> Separate these sections with the `@header` syntax.

These steps are further broken down.
- dependencies
    - `deps`
    - `makedeps`
    - `boostrapdeps`

- build commands
    - `prepare` 
    - `build`
    - `install` 

Dependencies separated into these different catagories are meaningfully different:
1. `deps`: Packages which are required to be installed for the package to work, and graft will require they aren't removed unless all packages for which they are dependencies are removed. 
2. `makedeps`: Packages that are required to be installed in order for the package to be built, but can be removed after installation with no consequences to free up storage space. 
3. `boostrapdeps`: Packages that allow for resolution of partially circular dependencies. If some feature of a package that your software depends on also depends on your software, create a bootstrap dependency, which will be installed, then the package can be built, then the original dependency (which should still be labeled in `deps`) will be built and installed, and any files installed by the boostrap dependency will be cleaned up.

The build command sections are purly to make reading a .graft file easier by creating logical separations between sections of the process. One can think of the build sections as one large shell script.

We will use an example package based on the first glibc pass in the Linux From Scratch book. It covers most functionality. Where neccesary, supplementary segments will be included.
<details open>
<summary><b>[Collapse]</b></summary>

```graft
@metadata
name: glibc-cross-toolchain
description: The C Standard Library for Linux
website: https://www.gnu.org/software/libc/
version: 2.44
license: GPL-3.0

@deps
linux-api-headers < 7.4
gcc-hostbuild

@makedeps
binutils-hostbuild

@bootstrapdeps
[gcc-hostbuild]gcc-hostbuild-hostglibc

@source
index_url: https://ftp.gnu.org/gnu/libc/
index_match: glibc-{1}.{2}.tar.xz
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

</details>

___

## Section Breakdown 

### Metadata
The first segment of the graft file is the `metadata`. This tells the package manager information about how to handle the package, what versions it should look for, and provides space to list information about the license, project website, etc. The metadata section for our example project looks like this:
```graft
@metadata
name: glibc-cross-toolchain
description: The C Standard Library for Linux
website: https://www.gnu.org/software/libc/
version: 2.44 ; hard-coded because of patches
license: GPL-3.0
```

All entries in the metadata section are key value pairs of \<attribute\> : \<value\>. Valid keys are:
- `name`
- `description`
- `website`
- `license`
- `version`

Only `name` and `version` are required. All attributes except `version` are parsed as plain strings, and allow for spaces, special characters, etc.

Of these attributes, only version may be present multiple times. One can either provide an exact semantic version, with any number of fields, or use the `auto` keyword. This keyword tells the package manager to find the latest version that satisfies all criteria, which come in the form of subsequent version quantifiers with semantic versions. The valid quantifiers are `=`, `!=`, `>`, `<`, `>=`, and `<=`.
```graft
@metadata
version: auto ; the latest detectable version of the package

version: auto < 14 ; the latest version of the package with major version 13 or less.

version: auto != 5.4.3 ; exclude a specific bugged version

version: auto > 3.0.1 ; apply multiple criteria to the package version
version: auto <= 5.1  ; subsequent criteria also need the `auto` keyword 
```
All valid version quantifiers can also be applied to dependencies.
___

### Dependencies
```graft
@deps
linux-api-headers < 7.4
gcc-hostbuild

@makedeps
binutils-hostbuild

@bootstrapdeps
[gcc-hostbuild]gcc-hostbuild-hostglibc
```
As explained above, dependencies are separated into three sections.

`@deps`: Needed for the package to function once installed. Guarenteed to not be removed by graft until the package itself is.

`@makedeps`: Needed at build time, not guarenteed to stay on the system.

`@bootstrapdeps`: A stand-in dependency that takes the place of the real runtime dependency until after the package is built. Used to resolve circular dependencies based on optionally enabled featues. For example: feature x of package A relies on Package B, feature y of package B relies on package A. One must be compiled once without the feature, and then again with after its dependency is present. 

The syntax for `@deps` and `@makedeps` is quite simple. 

\<dependency name\> \<version quantifier\> \<semantic version\>

Note that the `auto` keyword is not required. Just like in the `@metadata` region, a dependency can be listed multiple times to provide aditional constraints. A package with no listed constraints will default to the latest version allowed by its `.graft` file.

```graft
@deps
pkg_a < 10.0
pkg_a >= 7.0
pkg_b ; any version will do
```
> [!NOTE]
> comments in all non-build sections use the `;` prefix character for an inline comment. multi-line comments are not supported. In the build sections, use shell comments: `#`.

The package manager will search for a graft file for the dependency, and the actual version of the dependency is determined by the latest version satisfying all version criteria in both places. 

Bootstrap dependencies have one additional piece of syntax. Proceding the bootsrap dependency is the bracketed name for the dependency it subs in for. The dependency refferenced should still be in `@deps`.
___

### Sources
`@source` is the only header for which it is permissable to have multiple instances, one for each source.
```graft
@source
index_url: https://ftp.gnu.org/gnu/libc/
index_match: glibc-{1}.{2}.tar.xz
source_url: https://ftpmirror.gnu.org/glibc/glibc-{1}.{2}.tar.xz
hash: auto

@source
source_url: file+https://www.linuxfromscratch.org/patches/lfs/13.1/glibc-fhs-1.patch

@source
source_url: file+https://www.linuxfromscratch.org/patches/lfs/13.1/glibc-2.44-upstream_fixes-1.patch
```

Let's start with the second and third sources listed, since they are much simpler. the `file+` indicator tells the package manager that there is a file at this link, and to download it without doing anything extra. These two files are downloaded and placed in the source directory, for use of the 'patch' comand later in the build section. URLs ending with `.git` should be prefixed with `git+`, in which case the package manager will clone the repository with `--depth=1`, as opposed to downloading the file. For local files, an absolute path is sufficient.

If the package manager detects that the `source_url` points to a compressed archive (eg. tar.gz), it will be auto-extracted (assuming the url wasn't prefixed with `file+`). If the archive wouldn't extract into it's own folder, graft creates one with the same name as the archive (without the file extension).

> [!NOTE]
> Auto extration not yet implemented.

**Indexing**

In the previous example, the `index_url` value is an FTP server, which the package manager indexes by (non-recursively) listing all files that match the `index_match` value. `{1}` and `{2}` are standins for segments of the semantic version, and one may have as many segments as they want. The indexer will find all files on the FTP server that both match the pattern, and fulfill all version criteria listed in medatata, and select the latest version applicable.

For a git server, indexing is even easier. Let's take an git-based binary package for fzf (just an example).

```graft
@source
index_url: git+https://github.com/junegunn/fzf.git
index_match: v{1}.{2}.{3}
source_url: https://github.com/junegunn/fzf/releases/download/v{1}.{2}.{3}/fzf-{1}.{2}.{3}-linux_amd64.tar.gz
hash: auto

```
Just prefix the index url with `git+`, and set the index match to `v{1}.{2}.{3}` (adjusting for number of semantic version levels).

The semantic version levels deteced by the indexer can then be referenced in the source URL to download the correct source files automatically, without hard-coding any version info. This version information is also available at build time, through environment variables. `$V` contains the entire semantic version, `{1}.{2}.{3}...`. `$V1` contains just the first segment, `$V2` contains the just second, and so on.

> [!NOTE]
> Hashes don't do anything right now. Just leave as auto.

### Build Scripts

```graft
@prepare
if [ ! -e /lib64/ld-linux-x86-64.so.2 ] && [ -e /host/lib/ld-linux-x86-64.so.2 ]; then
  mkdir -p /lib64
  ln -sfv /host/lib/ld-linux-x86-64.so.2 /lib64/ld-linux-x86-64.so.2
fi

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

As mentioned above, the multiple segments `@prepare`, `@build`, and `@install` are conceptual in nature, and make no difference in functionality. The commands in each are concatinated and run as one shell script by `/bin/sh`. Environment variables, working directory, etc, do not change between segments.

In addition to the version environment variables listed above, two more are provided. `$GRAFT_DEST` is where all files should be installed. Treat this as a symbolic link to the root directory. Files will be copied only from this directory into the actual system during installation. The final available environment variable is `$TARGET`, which provides the system target triple.
