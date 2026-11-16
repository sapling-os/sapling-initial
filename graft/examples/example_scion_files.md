```scion
@metadata ; inline comment - @ tagged sections don't have to be in this order
name: example package that can have spaces in the name
description : it's my cool little package ; spaces around the colon are ignored
version : auto < 4.0 ; goes upstream to find the newest version matching all constraints
version : != 3.14.15 ; excludes specific bugged versions
version : auto >= 3.0 ; metadata lines aren't ordered
website: https://package.dev/this_cool_thing
license: GPL-2.0-only

@deps
package1 ; no qualifiers means Any
package2 < 4.0
package2 >= 2.0
package2 != 2.3

@makedeps
compiler > 1.0
autoconf
automake
pkgconf

@bootstrapdeps
[package2]bootstrap_p2 < 4.0
[package2]bootstrap_p2 >= 2.0
[package2]bootstrap_p2 != 2.3

@source
index_url: git+https://git.savannah.gnu.org/git/example.git
index_match: release-{1}_{2}_{3}
source_url: https://mirror.example.org/releases/example-{1}.{2}.{3}.tar.gz
hash: auto ; resolved and pinned into .scion.lock
hash_algorithm: sha512 ; optional, defaults to sha256

@prepare
autoreconf -fi

@build
./configure --prefix=/usr --enable-unicode --enable-affinity
make -j"$(nproc)"

@install
make DESTDIR="$GRAFT_DEST" install
```

```scion
@metadata
name: hello
description: GNU greeting utility
version: auto >= 2.10
version: auto < 3.0
website: https://www.gnu.org/software/hello/
license: GPL-3.0-or-later

@source
index_url: https://ftp.gnu.org/gnu/hello/
index_match: hello-{1}.{2}.tar.gz
index_match: hello-{1}.{2}.{3}.tar.gz
source_url: https://ftp.gnu.org/gnu/hello/hello-{1}.{2}.tar.gz
gpg: 325F650C4C2B6AD58807327A3602B07F55D0C732
hash: auto ; uses default sha256

@build
./configure --prefix=/usr
make -j"$(nproc)"

@install
make DESTDIR="$GRAFT_DEST" install
```

```scion
@metadata
name: cool-tool
description: A terminal utility built straight from Git tags
version: auto >= 1.0
license: MIT

@makedeps
cargo >= 1.80

@source
index_match: v{1}.{2}.{3}
source_url: git+https://codeberg.org/dev/cool-tool.git#tag=v{1}.{2}.{3}

@build
cargo build --release --locked

@install
install -Dm755 target/release/cool-tool "$GRAFT_DEST/usr/bin/cool-tool"
```

```scion
@metadata
name: legacy-lib
description: Pinned C library with an out-of-tree compiler fix
version: 1.2.4
license: BSD-3-Clause

@source
source_url: https://downloads.example.org/legacy-lib/v{1}.{2}/
source_match: legacy-lib-{1}.{2}.{3}-src-*.tar.xz
hash: e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855

@source
source_url: file+https://patches.example.org/legacy-lib/fix-gcc15.patch
hash: 8f434346648f6b96df89dda901c5176b10a6d83961dd3c1ac88b59b2dc327aa4

@prepare
patch -Np1 -i ../fix-gcc15.patch

@build
make PREFIX=/usr -j"$(nproc)"

@install
make PREFIX=/usr DESTDIR="$GRAFT_DEST" install
```
