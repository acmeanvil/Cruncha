// SPDX-License-Identifier: GPL-3.0-or-later
//! Review B (ADR-0032), AGENT: what an agent's Markdown becomes, as `proposals::prose_source`
//! sees it (`app/src-tauri/src/proposals.rs:62-82`): one `Piece::Prose(block)` is accepted unless
//! the block **is** an image or an image row. Does any other single block hold an image?
//! Run (in work/proseprobe): cargo test -- --nocapture
use cruncha_prose::{Block, Piece, assets, from_markdown, to_json};

#[test]
fn can_markdown_put_an_image_inside_another_block() {
    let h = "ab".repeat(32);
    let md = format!("![x](cruncha-asset:{h}){{mime=image/png px=40x20}}");
    let attempts: Vec<(&str, String)> = vec![
        ("an image alone", md.clone()),
        ("an image without attributes", format!("![x](cruncha-asset:{h})")),
        ("an image in a list item", format!("- {md}")),
        ("an image as a list item's second block", format!("- text\n\n  {md}")),
        ("an image in a quote", format!("> {md}")),
        ("an image in a quote, second block", format!("> text\n>\n> {md}")),
        ("an image inline in a sentence", format!("See {md} here")),
        ("an image after a line break", format!("See\n{md}")),
        ("two images on one line", format!("{md} {md}")),
        ("an image in a numbered list", format!("1. {md}")),
        ("a web image", "![x](https://example.com/x.png)".to_string()),
        ("raw HTML img", format!("<img src=\"cruncha-asset:{h}\">")),
        ("an image in a link", format!("[{md}](https://example.com)")),
    ];
    let mut routes = Vec::new();
    for (what, text) in attempts {
        let pieces = from_markdown(&text);
        let verdict = match pieces.as_slice() {
            [Piece::Prose(Block::Image(_) | Block::ImageRow(_))] => "an image block: refused by prose_source".to_string(),
            [Piece::Prose(b)] => {
                let a = assets(b);
                if !a.is_empty() {
                    routes.push(what);
                }
                format!("one block, accepted; image assets inside it: {} | {}", a.len(), to_json(b).chars().take(90).collect::<String>())
            }
            other => format!("{} pieces: refused by prose_source (one block per cell)", other.len()),
        };
        println!("{what:<42} {verdict}");
    }
    assert!(routes.is_empty(), "Markdown that prose_source accepts and that holds an image: {routes:?}");
}
