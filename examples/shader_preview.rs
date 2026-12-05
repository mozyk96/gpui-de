//! Render a WGSL fragment to stdout as binary PPM. With `--watch`, each
//! successful edit appends another PPM frame; diagnostics go to stderr.

#[cfg(not(target_family = "wasm"))]
fn main() -> glide_ui::gpui::Result<()> {
    use glide_ui::file_watch::FileWatch;
    use glide_ui::shaders::preview::{PreviewProgram, PreviewRenderer, PreviewTarget};
    use std::{env, fs, io::Write, path::PathBuf, sync::mpsc};

    async fn render(
        renderer: &PreviewRenderer,
        program: &PreviewProgram,
        target: &mut PreviewTarget,
    ) -> glide_ui::gpui::Result<()> {
        renderer.draw(program.pipeline(), &[], target).await?;
        let image = renderer.snapshot(target).await?;
        let (width, height) = target.dimensions();
        let mut output = std::io::BufWriter::new(std::io::stdout().lock());
        write!(output, "P6\n{width} {height}\n255\n")?;
        let bgra = image.as_bytes(0).expect("a snapshot has one frame");
        for pixel in bgra.as_chunks::<4>().0 {
            output.write_all(&[pixel[2], pixel[1], pixel[0]])?;
        }
        output.flush()?;
        Ok(())
    }

    let usage = "usage: shader_preview <source.wgsl> [--watch]";
    let mut args = env::args_os().skip(1);
    let path = PathBuf::from(args.next().ok_or_else(|| anyhow::anyhow!("{usage}"))?);
    let watch = match args.next() {
        None => false,
        Some(flag) if flag == "--watch" && args.next().is_none() => true,
        Some(_) => anyhow::bail!("{usage}"),
    };

    let (send, receive) = mpsc::channel();
    let watcher = if watch {
        Some(FileWatch::new(&path, move |event| {
            let _ = send.send(event);
        })?)
    } else {
        None
    };
    let path = watcher.as_ref().map_or(path.as_path(), FileWatch::path);
    pollster::block_on(async {
        let renderer = PreviewRenderer::new().await?;
        let mut target = renderer.create_target(256, 144).await?;
        let mut program =
            PreviewProgram::new(&renderer, &fs::read_to_string(path)?, "main").await?;
        render(&renderer, &program, &mut target).await?;
        if watch {
            for event in receive {
                if let Err(error) = event {
                    eprintln!("watch {}: {error}", path.display());
                    continue;
                }
                match program.reload(&renderer, path).await {
                    Ok(true) => render(&renderer, &program, &mut target).await?,
                    Ok(false) => {}
                    Err(error) => eprintln!("preview {}: {error}", path.display()),
                }
            }
        }
        Ok(())
    })
}

#[cfg(target_family = "wasm")]
fn main() {
    panic!("shader_preview requires a native GPU backend and filesystem");
}
