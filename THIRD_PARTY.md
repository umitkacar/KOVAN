# Third-party source inventory

The native core links libevent_core statically. Native builds copy the build platform’s libevent notice. The archives have it as `core/libevent-COPYING`, an installation as `licenses/libevent-COPYING`, and the Debian package in its copyright file. See [libevent](https://github.com/libevent/libevent).

KOVAN's own code uses the [Apache License 2.0](LICENSE). Included upstream files retain their original terms.

| Component | Source and scope | Terms |
| --- | --- | --- |
| tmux | [3.8a release archive](https://github.com/tmux/tmux/releases/download/3.8a/tmux-3.8a.tar.gz), extracted in [vendor/tmux](vendor/tmux) | [COPYING](licenses/tmux-COPYING) and the individual source headers, including the portability files under compat |
| GNU build support | [etc](vendor/tmux/etc) in the release archive | compile, depcomp, missing and ylwrap include [GPL v2 or later](licenses/GPL-2.0.txt) notices with the build-script exception. config.guess and config.sub carry [GPL v3 or later](licenses/GPL-3.0.txt) with their own exceptions. install-sh carries the X Consortium permission notice. See each file for its complete terms. |
| Generated build files | configure, aclocal.m4 and Makefile.in | Their embedded permission notices apply. aclocal.m4 includes additional macro notices. |
| Herdr | [v0.9.5](https://github.com/herdrdev/herdr/tree/2ecf19a92fc3a7fff75b6ce3655ef04f4625ec01/src/detect) | [Apache 2.0](LICENSE). See [NOTICE](NOTICE) for the adaptations and the three changed manifests. |

The tmux snapshot contains the source release and its build support. The separate upstream tools and regression directories are excluded. The original release digest is recorded in NOTICE. The [per-file checksums](licenses/tmux-3.8a.sha256) record the imported baseline so that future local patches can be reviewed independently. Keep the original checksums when making a local change and describe it in CHANGELOG.md.

Rust packages are resolved from [Cargo.lock](Cargo.lock). Optional system tools and libraries are documented in the [README](README.md#sources-and-credits).
