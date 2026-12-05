#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

outline() {
    awk '
        /^```/ { in_code = !in_code; print; next }
        in_code { print; next }
        /^## [0-9]+\./ { print $2 }
        /^\| `/ { split($0, columns, "|"); print columns[2] }
    ' "$1"
}

for language in uk ru; do
    if ! diff -u <(outline docs/en/book.md) <(outline "docs/$language/book.md"); then
        echo "Section numbers, reference rows, or executable examples differ for $language." >&2
        exit 1
    fi
done

cargo test --locked --doc --all-features
cargo doc --locked --no-deps --all-features
site="${CARGO_TARGET_DIR:-target}/doc"
cp docs/site.css "$site/glide-site.css"
rustdoc docs/index.md --markdown-css glide-site.css --out-dir "$site"
for language in en uk ru; do
    mkdir -p "$site/$language"
    rustdoc "docs/$language/book.md" --markdown-css ../glide-site.css --out-dir "$site/$language"
    page="$site/$language/book.html"
    sed "s/<html lang=\"en\">/<html lang=\"$language\">/" "$page" > "$page.new"
    mv "$page.new" "$page"
done
printf 'Documentation site: %s/index.html\n' "$site"
