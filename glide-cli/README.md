# Glide CLI

Install from this checkout with `cargo install --path glide-cli --locked`.
Use `glide --help` for the command list. See the [Glide Book](https://github.com/mozyk96/gpui-de/blob/master/docs/en/book.md)
for setup, templates, and platform support.

```sh
glide new hello --glide-path /path/to/glide
cd hello
glide run
```

Omit `--glide-path` when `glide-ui` is available in your Cargo registry.
