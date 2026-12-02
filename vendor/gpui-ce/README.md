# Vendored GPUI Community Edition backend

`linux/` and `wgpu/` are based on the source directories of the Apache-2.0
`gpui_ce_linux` and `gpui_ce_wgpu` crates, version 0.3.0. Both archives
identify upstream revision `58ff79777198b35e78467795eb50eb258d640eb9`
from [GPUI Community Edition](https://github.com/gpui-ce/gpui-ce).

See [LICENSE-APACHE](LICENSE-APACHE). Use the original registry crate sources
and the Git history of this directory when updating the snapshot.

GPUI-DE compiles these sources privately for Linux and FreeBSD. The local
changes connect the platform to the embedded WGPU renderer, enable the
upstream default Wayland and X11 implementations, and add the scene backdrop
pass to WGPU frame encoding. All shared GPUI types and renderer shader
utilities still come from the pinned registry crates.
