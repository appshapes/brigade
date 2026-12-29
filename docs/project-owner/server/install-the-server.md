# Install the server

`brigade-server` is one program with no database and no other service beside it. It is released with the
plugin, under one number.

In the examples `<version>` is a release of Brigade, such as `0.74.0`: the newest is the one the repository's
[releases](https://github.com/appshapes/brigade/releases) mark as latest. When a release changed nothing in the server, its notes say so, and yours needs no update.

## Versions before 0.74.0

The server had a number of its own up to 0.19.0, and the next one is 0.74.0, the plugin's: nothing lies between them, and the
update is one like any other. What changed is where it is downloaded: under the tag `v<version>`, no longer under `server-v<version>`. A
script that names the old one has to be changed, because there is no `server-v0.74.0`:

| | Address of a file |
| --- | --- |
| up to 0.19.0 | `https://github.com/appshapes/brigade/releases/download/server-v0.19.0/brigade-server_0.19.0_linux_amd64` |
| from 0.74.0 on | `https://github.com/appshapes/brigade/releases/download/v0.74.0/brigade-server_0.74.0_linux_amd64` |

The tag that `cargo install` names changed in the same way. The names of the files and of the image stay, and the servers up to 0.19.0 stay
where they are.

## What runs it

| Machine | |
| --- | --- |
| Linux, x86-64 or ARM (aarch64) | glibc 2.36 or later: Debian 12, Ubuntu 24.04 and later |
| macOS, Apple silicon | |
| Windows | not supported: the log the server keeps, [Cavalry](https://github.com/appshapes/cavalry), runs on Linux and macOS |

This is the server's machine only. A member's machine runs the plugin and needs nothing of this, Windows included.

## The release binary

```sh
v=<version>
base=https://github.com/appshapes/brigade/releases/download/v$v
curl -fLO $base/brigade-server_${v}_linux_amd64
curl -fLO $base/checksums.txt
sha256sum --check --ignore-missing checksums.txt
sudo install -m 0755 brigade-server_${v}_linux_amd64 /usr/local/bin/brigade-server
brigade-server --version
```

The other two names are `brigade-server_<version>_linux_arm64` and `brigade-server_<version>_darwin_arm64`. On
macOS, `shasum -a 256 --check --ignore-missing checksums.txt` is the check.

## By crate

```sh
cargo install --git https://github.com/appshapes/brigade --tag v<version> brigade-server --locked
```

Cargo builds the tagged source with the versions its lock file names and puts `brigade-server` in `~/.cargo/bin`.
It needs Rust 1.89 or later, `git` and a C compiler. `--locked` matters: without it Cargo picks newer versions
than the release was tested with. `cargo install brigade-server` from crates.io does not work yet: crates.io takes
no crate that depends on a git repository, and Cavalry is not published there before its first release.

## The image

```sh
docker pull ghcr.io/appshapes/brigade-server:<version>
```

The image holds the same program on Debian's slim base, runs as a user that is not root and keeps everything in
the volume `/data`. [Run the server](run-the-server.md#as-a-container) has the `docker run` line.

## From a clone

`make server-build` in a clone of the repository builds `server/target/release/brigade-server` with the pinned
toolchain. [Change the server](../../developer/change/server.md) is the developer's page.
