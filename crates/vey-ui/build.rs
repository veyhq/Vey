use std::{
    collections::{BTreeMap, HashMap},
    hash::{Hash, Hasher},
    path::{Path, PathBuf},
};

fn main() {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let config = slint_build::CompilerConfiguration::new().with_library_paths(HashMap::from([(
        "vey-lrc".into(),
        root.join("third-party/braccato-rust/crates/slint/ui"),
    )]));
    // Native platforms have independently editable screen trees. The browser
    // keeps its responsive shell; the override lets host fixtures render the
    // Android tree without cross-compiling.
    println!("cargo:rerun-if-env-changed=VEY_UI_LAYOUT");
    println!("cargo:rerun-if-env-changed=SLINT_EMBED_RESOURCES");
    println!("cargo:rerun-if-changed=build.rs");
    let target = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let selected = std::env::var("VEY_UI_LAYOUT").unwrap_or_else(|_| {
        if target == "android" {
            "mobile"
        } else if target == "unknown" {
            "web"
        } else {
            "pc"
        }
        .into()
    });
    let source = match selected.as_str() {
        "mobile" => root.join("crates/vey-ui/src/mobile/main.slint"),
        "pc" => root.join("crates/vey-ui/src/pc/main.slint"),
        "web" => root.join("ui/main.slint"),
        other => panic!("invalid VEY_UI_LAYOUT: {other}"),
    };
    let embed_flag = std::env::var("SLINT_EMBED_RESOURCES").unwrap_or_default();
    let layout_out = out_dir.join(&selected);
    let cache_dir = root.join("target/vey-ui-cache").join(&selected);
    let cache_stamp = compute_slint_inputs_hash(&root, &source, &selected, &embed_flag);
    // Keep exact Cargo dependency tracking across the active layout's inputs on both cache hit and miss.
    emit_slint_rerun_directives(&root, &source, &selected);
    if !restore_cached_ui(&cache_dir, &layout_out, &cache_stamp) {
        // All entry points use the same output basename for include_modules and fonts.
        slint_build::compile_with_config(source, config).expect("failed to compile Slint UI");
        export_bundled_fonts(&root, &out_dir);
        split_generated_ui_into_submodules(&out_dir, &layout_out);
        let _ = std::fs::write(layout_out.join("stamp.txt"), &cache_stamp);
        save_cached_ui(&cache_dir, &layout_out, &cache_stamp);
    }
    println!(
        "cargo:rustc-env=SLINT_INCLUDE_GENERATED={}",
        layout_out.join("main.rs").display()
    );
}

fn collect_slint_inputs(root: &Path, entry: &Path, layout: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut dirs = vec![
        root.join("ui"),
        root.join("third-party/braccato-rust/crates/slint/ui"),
        root.join("assets/icons"),
    ];
    match layout {
        "pc" => dirs.push(root.join("crates/vey-ui/src/pc")),
        "mobile" => dirs.push(root.join("crates/vey-ui/src/mobile")),
        _ => {}
    }
    for dir in dirs {
        collect_slint_dir(&dir, &mut files);
    }
    if !files.iter().any(|p| p == entry) {
        files.push(entry.to_path_buf());
    }
    files.sort();
    files.dedup();
    files
}

fn collect_slint_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_slint_dir(&path, out);
        } else if matches!(
            path.extension().and_then(|e| e.to_str()),
            Some("slint" | "svg")
        ) {
            out.push(path);
        }
    }
}

fn emit_slint_rerun_directives(root: &Path, entry: &Path, layout: &str) {
    for path in collect_slint_inputs(root, entry, layout) {
        println!("cargo:rerun-if-changed={}", path.display());
    }
}

fn compute_slint_inputs_hash(root: &Path, entry: &Path, layout: &str, embed: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    "vey-ui-cache-v2".hash(&mut hasher);
    layout.hash(&mut hasher);
    embed.hash(&mut hasher);
    for path in collect_slint_inputs(root, entry, layout) {
        path.to_string_lossy().hash(&mut hasher);
        if let Ok(bytes) = std::fs::read(&path) {
            bytes.hash(&mut hasher);
        }
    }
    format!("{:016x}", hasher.finish())
}

fn restore_cached_ui(cache_dir: &Path, layout_out: &Path, stamp: &str) -> bool {
    if std::fs::read_to_string(layout_out.join("stamp.txt"))
        .is_ok_and(|saved| saved.trim() == stamp)
        && layout_out.join("main.rs").is_file()
    {
        return true;
    }
    let Ok(saved_stamp) = std::fs::read_to_string(cache_dir.join("stamp.txt")) else {
        return false;
    };
    if saved_stamp.trim() != stamp {
        return false;
    }
    let cached_main = cache_dir.join("main.rs");
    let cached_chunks = cache_dir.join("ui_chunks");
    let Ok(main_content) = std::fs::read_to_string(&cached_main) else {
        return false;
    };
    let Ok(entries) = std::fs::read_dir(&cached_chunks) else {
        return false;
    };
    let dst_chunks = layout_out
        .join("slint_generatedMainWindow")
        .join("ui_chunks");
    if std::fs::create_dir_all(&dst_chunks).is_err() {
        return false;
    }
    let mut copied_names = std::collections::HashSet::new();
    for entry in entries.flatten() {
        let src = entry.path();
        if src.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let Ok(content) = std::fs::read_to_string(&src) else {
            return false;
        };
        let name = entry.file_name();
        let dst = dst_chunks.join(&name);
        write_if_changed(&dst, &content);
        copied_names.insert(name);
    }
    if let Ok(existing) = std::fs::read_dir(&dst_chunks) {
        for entry in existing.flatten() {
            if !copied_names.contains(&entry.file_name()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    write_if_changed(&layout_out.join("main.rs"), &main_content);
    let _ = std::fs::write(layout_out.join("stamp.txt"), stamp);
    true
}

fn save_cached_ui(cache_dir: &Path, layout_out: &Path, stamp: &str) {
    let dst_chunks = cache_dir.join("ui_chunks");
    if std::fs::create_dir_all(&dst_chunks).is_err() {
        return;
    }
    if let Ok(main_content) = std::fs::read_to_string(layout_out.join("main.rs")) {
        write_if_changed(&cache_dir.join("main.rs"), &main_content);
    }
    let src_chunks = layout_out
        .join("slint_generatedMainWindow")
        .join("ui_chunks");
    let mut saved_names = std::collections::HashSet::new();
    if let Ok(entries) = std::fs::read_dir(&src_chunks) {
        for entry in entries.flatten() {
            let src = entry.path();
            if src.extension().and_then(|e| e.to_str()) == Some("rs") {
                if let Ok(content) = std::fs::read_to_string(&src) {
                    let name = entry.file_name();
                    write_if_changed(&dst_chunks.join(&name), &content);
                    saved_names.insert(name);
                }
            }
        }
    }
    if let Ok(existing) = std::fs::read_dir(&dst_chunks) {
        for entry in existing.flatten() {
            if !saved_names.contains(&entry.file_name()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
    let _ = std::fs::write(cache_dir.join("stamp.txt"), stamp);
}

/// Expose Slint's existing embedded font bytes to native lyric shaping. This
/// avoids embedding a second copy of each font in the player library. Slint's
/// generated Rust is version-specific, so fail the build if its format changes.
fn export_bundled_fonts(root: &Path, out_dir: &Path) {
    let path = out_dir.join("main.rs");
    let mut generated = std::fs::read_to_string(&path).expect("read generated Slint UI");
    let fonts = [
        ("Satoshi-500.otf", "FONT_SATOSHI_500"),
        ("Satoshi-700.otf", "FONT_SATOSHI_700"),
        ("Roboto.ttf", "FONT_ROBOTO"),
        ("NotoSans.ttf", "FONT_NOTO_SANS"),
        ("NotoSansJP.ttf", "FONT_NOTO_SANS_JP"),
    ];
    // Slint's opt-out uses font paths instead of embedded resources. Keep
    // native shaping functional in this development mode with one own copy.
    if std::env::var("SLINT_EMBED_RESOURCES").as_deref() == Ok("false") {
        for (file, alias) in fonts {
            let font = root.join("assets/fonts").join(file);
            generated.push_str(&format!(
                "\npub static {alias}: &[u8] = include_bytes!({font:?});\n"
            ));
        }
        std::fs::write(path, generated).expect("export fallback font resources");
        return;
    }
    assert!(
        generated.contains("mod slint_generatedMainWindow"),
        "unexpected Slint module name"
    );
    let mut exports = Vec::new();
    for (file, alias) in fonts {
        let marker = format!("{file}\")");
        let mut hits = generated.match_indices(&marker).filter(|(position, _)| {
            let start = generated[..*position].rfind('\n').map_or(0, |i| i + 1);
            let end = generated[*position..]
                .find('\n')
                .map_or(generated.len(), |i| *position + i);
            let line = &generated[start..end];
            line.trim_start()
                .starts_with("static SLINT_EMBEDDED_RESOURCE_")
                && line.contains("include_bytes")
        });
        let position = hits
            .next()
            .unwrap_or_else(|| panic!("missing embedded font {file}"))
            .0;
        assert!(hits.next().is_none(), "ambiguous embedded font {file}");
        let start = generated[..position].rfind('\n').map_or(0, |i| i + 1);
        let end = generated[position..]
            .find('\n')
            .map_or(generated.len(), |i| position + i);
        let line = &generated[start..end];
        let declaration = line.trim_start();
        assert!(
            declaration.starts_with("static SLINT_EMBEDDED_RESOURCE_")
                && line.contains("include_bytes"),
            "unexpected font declaration for {file}"
        );
        let name = declaration
            .split_whitespace()
            .nth(1)
            .expect("font static name")
            .to_owned();
        let offset = start + (line.len() - declaration.len());
        generated.insert_str(offset, "pub ");
        exports.push((name, alias));
    }
    for (name, alias) in exports {
        generated.push_str(&format!(
            "\npub use self::slint_generatedMainWindow::{name} as {alias};\n"
        ));
    }
    std::fs::write(path, generated).expect("export Slint font resources");
}

/// Split Slint's monolithic ~38 MB `main.rs` into content-addressed submodule
/// chunks (`ui_chunks/part_NN.rs`) inside `mod slint_generatedMainWindow`.
///
/// Why this helps:
/// - `rustc` incremental compilation caches HIR/MIR/typeck per Rust module;
///   unchanged component chunks keep their content hash and mtime on rebuilds.
/// - Parallel codegen units (`codegen-units`) can distribute modules across
///   CPU cores instead of serializing one giant module.
/// - Only writes a chunk file when its hash actually changed so incremental
///   compilation sees unchanged files.
fn split_generated_ui_into_submodules(slint_out_dir: &Path, layout_out: &Path) {
    const TARGET_CHUNKS: usize = 48;
    let src_main_path = slint_out_dir.join("main.rs");
    let source = std::fs::read_to_string(&src_main_path).expect("read generated main.rs");
    std::fs::create_dir_all(layout_out).expect("create layout output dir");
    let dst_main_path = layout_out.join("main.rs");

    let Some(mod_open_idx) = source.find("mod slint_generatedMainWindow {") else {
        write_if_changed(&dst_main_path, &source);
        return;
    };
    let body_start = mod_open_idx + "mod slint_generatedMainWindow {".len();
    // Locate the matching closing `}` of `mod slint_generatedMainWindow`.
    let Some(mod_close_idx) = find_matching_brace(&source, body_start - 1) else {
        write_if_changed(&dst_main_path, &source);
        return;
    };

    let body = &source[body_start..mod_close_idx];
    let items = split_top_level_items(body);
    if items.len() < 40 {
        write_if_changed(&dst_main_path, &source);
        return;
    }

    // Separate root declarations (types, globals, SharedGlobals, r#MainWindow, embedded
    // resources) from `impl` blocks for `Inner*` component structs.
    // Child modules in Rust have full access to all private fields/items in their parent
    // module, and inherent methods in child modules are promoted to `pub(super)`.
    let mut root_items = Vec::new();
    let mut impl_items = Vec::new();
    for item in items {
        let trimmed = item.trim_start();
        let after_attrs = strip_leading_attrs(trimmed);
        if after_attrs.starts_with("impl ") || after_attrs.starts_with("impl<") {
            let key = impl_group_key(after_attrs);
            if key == "SharedGlobals"
                || key.starts_with("r#")
                || !key.starts_with("Inner")
            {
                root_items.push(item);
            } else {
                impl_items.push(item);
            }
        } else {
            root_items.push(item);
        }
    }
    if impl_items.len() < TARGET_CHUNKS * 2 {
        write_if_changed(&dst_main_path, &source);
        return;
    }

    // Group all impl blocks (inherent + trait impls) by canonical target type name
    // so inherent methods and ItemTree/PinnedDrop/RepeatedItemTree live in the same module.
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for item in impl_items {
        let after_attrs = strip_leading_attrs(item.trim_start());
        let key = impl_group_key(after_attrs);
        let rewritten = if is_inherent_impl(after_attrs) {
            promote_inherent_fns(item)
        } else {
            item.to_string()
        };
        groups.entry(key).or_default().push(rewritten);
    }

    // Balance chunk byte sizes deterministically (LPT greedy bin-packing) so no single
    // chunk accumulates multi-megabyte components and stalls parallel rustc/LLVM codegen.
    let mut sized_groups: Vec<(usize, String, Vec<String>)> = groups
        .into_iter()
        .map(|(key, group_items)| {
            let bytes: usize = group_items.iter().map(String::len).sum();
            (bytes, key, group_items)
        })
        .collect();
    sized_groups.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));

    let mut buckets: Vec<Vec<String>> = vec![Vec::new(); TARGET_CHUNKS];
    let mut bucket_sizes = vec![0usize; TARGET_CHUNKS];
    for (bytes, _key, group_items) in sized_groups {
        let (bucket, _) = bucket_sizes
            .iter()
            .enumerate()
            .min_by_key(|&(_, &sz)| sz)
            .unwrap();
        bucket_sizes[bucket] += bytes;
        buckets[bucket].extend(group_items);
    }

    let chunks_dir = layout_out
        .join("slint_generatedMainWindow")
        .join("ui_chunks");
    std::fs::create_dir_all(&chunks_dir).expect("create ui_chunks dir");

    let mut mod_decls = String::new();
    let mut active_files = std::collections::HashSet::new();
    for (idx, bucket) in buckets.iter().enumerate() {
        if bucket.is_empty() {
            continue;
        }
        let file_name = format!("part_{idx:02}.rs");
        let chunk_path = chunks_dir.join(&file_name);
        let mut chunk_content = String::with_capacity(
            bucket.iter().map(|s| s.len() + 2).sum::<usize>() + 128,
        );
        chunk_content.push_str("#![allow(non_snake_case, non_camel_case_types, unused_braces, unused_parens, dead_code, unused_imports, clippy::all)]\nuse super::*;\n");
        for item in bucket {
            chunk_content.push_str(item);
            chunk_content.push('\n');
        }
        write_if_changed(&chunk_path, &chunk_content);
        active_files.insert(std::ffi::OsString::from(&file_name));
        mod_decls.push_str(&format!(
            "#[path = \"ui_chunks/{file_name}\"] mod ui_part_{idx:02};\n"
        ));
    }
    if let Ok(existing) = std::fs::read_dir(&chunks_dir) {
        for entry in existing.flatten() {
            if !active_files.contains(&entry.file_name()) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    let mut rebuilt = String::with_capacity(source.len() / 8 + mod_decls.len() + 4096);
    rebuilt.push_str(&source[..body_start]);
    rebuilt.push('\n');
    for item in root_items {
        rebuilt.push_str(item);
        rebuilt.push('\n');
    }
    rebuilt.push_str(&mod_decls);
    rebuilt.push_str(&source[mod_close_idx..]);
    write_if_changed(&dst_main_path, &rebuilt);
    let _ = std::fs::remove_file(&src_main_path);
}

fn write_if_changed(path: &Path, content: &str) {
    if let Ok(existing) = std::fs::read_to_string(path) {
        if existing == content {
            return;
        }
    }
    std::fs::write(path, content).expect("write generated UI chunk");
}

fn strip_leading_attrs(mut s: &str) -> &str {
    loop {
        s = s.trim_start();
        if !s.starts_with('#') {
            return s;
        }
        let rest = s[1..].trim_start();
        if !rest.starts_with('[') {
            return s;
        }
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        let mut depth = 0usize;
        while i < bytes.len() {
            match bytes[i] {
                b'[' => depth += 1,
                b']' => {
                    depth -= 1;
                    if depth == 0 {
                        s = &rest[i + 1..];
                        break;
                    }
                }
                b'"' => {
                    i += 1;
                    while i < bytes.len() {
                        if bytes[i] == b'\\' {
                            i += 2;
                            continue;
                        }
                        if bytes[i] == b'"' {
                            break;
                        }
                        i += 1;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if depth != 0 {
            return s;
        }
    }
}

fn impl_group_key(item: &str) -> String {
    let header = item.split('{').next().unwrap_or(item).trim();
    let target = if let Some((_, after_for)) = header.rsplit_once(" for ") {
        after_for.trim()
    } else if let Some(rest) = header.strip_prefix("impl") {
        let rest = rest.trim_start();
        if let Some(after_gen) = rest.strip_prefix('<') {
            after_gen.split_once('>').map_or(rest, |(_, tail)| tail.trim())
        } else {
            rest
        }
    } else {
        header
    };
    target
        .split(|c: char| c.is_whitespace() || c == '<')
        .next()
        .unwrap_or(target)
        .to_string()
}

fn is_inherent_impl(item: &str) -> bool {
    let header = item.split('{').next().unwrap_or(item);
    !header.contains(" for ")
}

/// Promote top-level private `fn ` / `unsafe fn ` / `const fn ` inside an inherent
/// `impl Inner* { ... }` block to `pub(super) ...` so sibling chunks can call them.
fn promote_inherent_fns(item: &str) -> String {
    let Some(open) = item.find('{') else {
        return item.to_string();
    };
    let mut out = String::with_capacity(item.len() + 512);
    out.push_str(&item[..=open]);
    let body = &item[open + 1..];
    let bytes = body.as_bytes();
    let mut i = 0usize;
    let mut depth = 0usize;
    while i < bytes.len() {
        let rem = &body[i..];
        if depth == 0 && (rem.starts_with("fn ") || rem.starts_with("const fn ") || rem.starts_with("unsafe fn ")) {
            let prev_is_ident = i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let tail = out.trim_end();
            let already_pub = tail.ends_with("pub")
                || tail.ends_with("pub(super)")
                || tail.ends_with("pub(crate)")
                || tail.ends_with("pub (super)")
                || tail.ends_with("pub (crate)");
            if !prev_is_ident && !already_pub {
                out.push_str("pub(super) ");
            }
        }
        match bytes[i] {
            b'"' => {
                let start = i;
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                out.push_str(&body[start..i]);
            }
            b'\'' => {
                let start = i;
                if i + 2 < bytes.len() && bytes[i + 1] == b'\\' {
                    i += 2;
                    while i < bytes.len() && bytes[i] != b'\'' {
                        i += 1;
                    }
                    i = (i + 1).min(bytes.len());
                } else if i + 2 < bytes.len() && bytes[i + 2] == b'\'' {
                    i += 3;
                } else {
                    i += 1;
                }
                out.push_str(&body[start..i]);
            }
            b'{' => {
                depth += 1;
                out.push('{');
                i += 1;
            }
            b'}' => {
                depth = depth.saturating_sub(1);
                out.push('}');
                i += 1;
            }
            _ => {
                let ch = body[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}

/// Find the byte offset of the `}` matching the `{` at `open_idx`, skipping
/// string literals, char literals, byte strings, and comments.
fn find_matching_brace(src: &str, open_idx: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let mut i = open_idx;
    let mut depth = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            b'\'' => {
                // Distinguish char literal `'x'` / `'\n'` from lifetime `'a` / `'static`.
                if i + 2 < bytes.len() && bytes[i + 1] == b'\\' {
                    i += 2;
                    while i < bytes.len() && bytes[i] != b'\'' {
                        i += 1;
                    }
                    i = (i + 1).min(bytes.len());
                } else if i + 2 < bytes.len() && bytes[i + 2] == b'\'' {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            b'{' => {
                depth += 1;
                i += 1;
            }
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(i);
                }
                i += 1;
            }
            _ => i += 1,
        }
    }
    None
}

/// Split the body of `mod slint_generatedMainWindow` into top-level Rust items
/// (each terminated at brace/bracket/paren depth 0 by `;` or closing `}`).
fn split_top_level_items(body: &str) -> Vec<&str> {
    let bytes = body.as_bytes();
    let mut items = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut brace_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < bytes.len() {
                    if bytes[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    if bytes[i] == b'"' {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
            }
            b'\'' => {
                if i + 2 < bytes.len() && bytes[i + 1] == b'\\' {
                    i += 2;
                    while i < bytes.len() && bytes[i] != b'\'' {
                        i += 1;
                    }
                    i = (i + 1).min(bytes.len());
                } else if i + 2 < bytes.len() && bytes[i + 2] == b'\'' {
                    i += 3;
                } else {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'/' => {
                i += 2;
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < bytes.len() && bytes[i + 1] == b'*' => {
                i += 2;
                while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(bytes.len());
            }
            b'{' => {
                brace_depth += 1;
                i += 1;
            }
            b'}' => {
                brace_depth = brace_depth.saturating_sub(1);
                i += 1;
                if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 {
                    let slice = body[start..i].trim();
                    if !slice.is_empty() {
                        items.push(slice);
                    }
                    start = i;
                }
            }
            b'(' => {
                paren_depth += 1;
                i += 1;
            }
            b')' => {
                paren_depth = paren_depth.saturating_sub(1);
                i += 1;
            }
            b'[' => {
                bracket_depth += 1;
                i += 1;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
                i += 1;
            }
            b';' if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 => {
                i += 1;
                let slice = body[start..i].trim();
                if !slice.is_empty() {
                    items.push(slice);
                }
                start = i;
            }
            _ => i += 1,
        }
    }
    let tail = body[start..].trim();
    if !tail.is_empty() {
        items.push(tail);
    }
    items
}
