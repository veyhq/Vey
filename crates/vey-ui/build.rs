use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    hash::{Hash, Hasher},
    path::{Component, Path, PathBuf},
};

fn main() {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap())
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf();
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let vey_lrc_ui = root.join("third-party/braccato-rust/crates/slint/ui");
    let config = slint_build::CompilerConfiguration::new()
        .with_library_paths(HashMap::from([("vey-lrc".into(), vey_lrc_ui.clone())]));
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
    let inputs = collect_slint_inputs(&vey_lrc_ui, &source);
    let cache_stamp = compute_slint_inputs_hash(&inputs, &selected, &embed_flag);
    // Keep exact Cargo dependency tracking across the active layout's transitive inputs.
    for path in &inputs {
        println!("cargo:rerun-if-changed={}", path.display());
    }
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

fn normalize_path(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(out.components().next_back(), Some(Component::Normal(_))) {
                    out.pop();
                } else {
                    out.push(comp);
                }
            }
            _ => out.push(comp),
        }
    }
    out
}

fn resolve_slint_ref(base_dir: &Path, vey_lrc_ui: &Path, spec: &str) -> Option<PathBuf> {
    if spec == "std-widgets.slint" || spec.starts_with("std-widgets") {
        return None;
    }
    let raw = if let Some(rest) = spec.strip_prefix("@vey-lrc/") {
        vey_lrc_ui.join(rest)
    } else if spec.starts_with("@") {
        return None;
    } else {
        base_dir.join(spec)
    };
    Some(normalize_path(&raw))
}

fn extract_quoted_refs(line: &str, out: &mut Vec<String>) {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            i += 1;
            let start = i;
            while i < bytes.len() {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    out.push(line[start..i].to_owned());
                    i += 1;
                    break;
                }
                i += 1;
            }
        } else {
            i += 1;
        }
    }
}

fn collect_slint_inputs(vey_lrc_ui: &Path, entry: &Path) -> Vec<PathBuf> {
    let mut visited_slint = BTreeSet::new();
    let mut all_files = BTreeSet::new();
    let mut queue = vec![normalize_path(entry)];

    while let Some(file) = queue.pop() {
        if !visited_slint.insert(file.clone()) {
            continue;
        }
        all_files.insert(file.clone());
        let Ok(content) = std::fs::read_to_string(&file) else {
            continue;
        };
        let dir = file.parent().unwrap_or_else(|| Path::new("."));
        let mut idx = 0usize;
        let bytes = content.as_bytes();
        while idx < bytes.len() {
            // Skip comments
            if idx + 1 < bytes.len() && bytes[idx] == b'/' && bytes[idx + 1] == b'/' {
                idx += 2;
                while idx < bytes.len() && bytes[idx] != b'\n' {
                    idx += 1;
                }
                continue;
            }
            if idx + 1 < bytes.len() && bytes[idx] == b'/' && bytes[idx + 1] == b'*' {
                idx += 2;
                while idx + 1 < bytes.len() && !(bytes[idx] == b'*' && bytes[idx + 1] == b'/') {
                    idx += 1;
                }
                idx = (idx + 2).min(bytes.len());
                continue;
            }
            let rem = &content[idx..];
            if rem.starts_with("@image-url(") {
                let after = &rem["@image-url(".len()..];
                if let Some(close) = after.find(')') {
                    let mut refs = Vec::new();
                    extract_quoted_refs(&after[..close], &mut refs);
                    for spec in refs {
                        if let Some(resolved) = resolve_slint_ref(dir, vey_lrc_ui, &spec) {
                            if resolved.exists() {
                                all_files.insert(resolved);
                            }
                        }
                    }
                    idx += "@image-url(".len() + close + 1;
                    continue;
                }
            }
            let prev_is_ident =
                idx > 0 && (bytes[idx - 1].is_ascii_alphanumeric() || bytes[idx - 1] == b'_');
            if !prev_is_ident && rem.starts_with("import") {
                let after_kw = rem.as_bytes().get("import".len()).copied();
                if matches!(after_kw, Some(b' ' | b'\t' | b'\r' | b'\n' | b'"' | b'{')) {
                    if let Some(semi) = rem.find(';') {
                        let stmt = &rem[..semi];
                        let mut refs = Vec::new();
                        extract_quoted_refs(stmt, &mut refs);
                        for spec in refs {
                            if let Some(resolved) = resolve_slint_ref(dir, vey_lrc_ui, &spec) {
                                if resolved.exists() {
                                    if resolved.extension().and_then(|e| e.to_str()) == Some("slint")
                                    {
                                        queue.push(resolved);
                                    } else {
                                        all_files.insert(resolved);
                                    }
                                }
                            }
                        }
                        idx += semi + 1;
                        continue;
                    }
                }
            }
            let ch = rem.chars().next().unwrap();
            idx += ch.len_utf8();
        }
    }

    all_files.into_iter().collect()
}

fn compute_slint_inputs_hash(inputs: &[PathBuf], layout: &str, embed: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    "vey-ui-cache-v9".hash(&mut hasher);
    layout.hash(&mut hasher);
    embed.hash(&mut hasher);
    for path in inputs {
        path.to_string_lossy().hash(&mut hasher);
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        if matches!(ext, "slint" | "svg" | "ttf" | "otf") {
            if let Ok(bytes) = std::fs::read(path) {
                bytes.hash(&mut hasher);
            }
        } else if let Ok(meta) = std::fs::metadata(path) {
            meta.len().hash(&mut hasher);
            if let Ok(modified) = meta.modified() {
                if let Ok(dur) = modified.duration_since(std::time::UNIX_EPOCH) {
                    dur.as_nanos().hash(&mut hasher);
                }
            }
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
    let dst_root = layout_out.join("slint_generatedMainWindow");
    let dst_chunks = dst_root.join("ui_chunks");
    if std::fs::create_dir_all(&dst_chunks).is_err() {
        return false;
    }
    let cached_res = cache_dir.join("ui_resources.rs");
    if cached_res.is_file() {
        let Ok(res_content) = std::fs::read_to_string(&cached_res) else {
            return false;
        };
        write_if_changed(&dst_root.join("ui_resources.rs"), &res_content);
    }
    let mut copied_names = HashSet::new();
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
    let src_root = layout_out.join("slint_generatedMainWindow");
    let src_res = src_root.join("ui_resources.rs");
    if src_res.is_file() {
        if let Ok(res_content) = std::fs::read_to_string(&src_res) {
            write_if_changed(&cache_dir.join("ui_resources.rs"), &res_content);
        }
    }
    let src_chunks = src_root.join("ui_chunks");
    let mut saved_names = HashSet::new();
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

/// Split Slint's generated `main.rs` into:
/// - `ui_resources.rs` (all `SLINT_EMBEDDED_RESOURCE_*` blobs, isolating 12+ MB of font/icon data from CGU 0)
/// - 64 balanced `ui_chunks/part_NN.rs` submodules containing:
///   1) `#[derive(FieldOffsets)]` component struct definitions + `ItemTreeVTable_static!` blocks
///      (distributing proc-macro expansion and CGU codegen across all cores instead of piling into CGU 0)
///   2) `impl` blocks for `Inner*` and `r#MainWindow`, with oversized inherent `impl`s split at
///      method boundaries so no single chunk stalls parallel rustc/LLVM codegen.
fn split_generated_ui_into_submodules(slint_out_dir: &Path, layout_out: &Path) {
    const TARGET_CHUNKS: usize = 64;
    const MAX_IMPL_BYTES: usize = 72 * 1024;
    let src_main_path = slint_out_dir.join("main.rs");
    let source = std::fs::read_to_string(&src_main_path).expect("read generated main.rs");
    std::fs::create_dir_all(layout_out).expect("create layout output dir");
    let dst_main_path = layout_out.join("main.rs");

    let Some(mod_open_idx) = source.find("mod slint_generatedMainWindow {") else {
        write_if_changed(&dst_main_path, &source);
        return;
    };
    let body_start = mod_open_idx + "mod slint_generatedMainWindow {".len();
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

    // Identify global Inner* structs referenced inside `struct SharedGlobals` so they stay at root.
    let mut global_inner_types = HashSet::new();
    for item in &items {
        let after_attrs = strip_leading_attrs(item.trim_start());
        if after_attrs.starts_with("struct SharedGlobals")
            || after_attrs.starts_with("pub struct SharedGlobals")
        {
            for tok in after_attrs.split(|c: char| !c.is_ascii_alphanumeric() && c != '_') {
                if tok.starts_with("Inner") {
                    global_inner_types.insert(tok.to_owned());
                }
            }
        }
    }

    // First pass: identify all component types that have impls we will move to chunks.
    let mut movable_structs = HashSet::new();
    for item in &items {
        let after_attrs = strip_leading_attrs(item.trim_start());
        if after_attrs.starts_with("impl ") || after_attrs.starts_with("impl<") {
            let key = impl_group_key(after_attrs);
            if key.starts_with("Inner")
                && key != "SharedGlobals"
                && !global_inner_types.contains(&key)
            {
                movable_structs.insert(key);
            }
        }
    }

    let mut root_items = Vec::new();
    let mut resource_items = Vec::new();
    // Group per-component items that must stay together (struct def + ItemTreeVTable_static! + trait impls)
    // vs splittable method units (for large inherent impls).
    let mut component_defs: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut packable_units: Vec<(String, String)> = Vec::new();

    for item in items {
        let trimmed = item.trim_start();
        let after_attrs = strip_leading_attrs(trimmed);

        if is_embedded_resource_item(after_attrs) {
            resource_items.push(promote_resource_pub(trimmed));
            continue;
        }

        if let Some(struct_name) = extract_struct_name(after_attrs) {
            if movable_structs.contains(&struct_name) {
                component_defs
                    .entry(struct_name)
                    .or_default()
                    .push(promote_struct_pub(trimmed));
                continue;
            }
            if struct_name == "SharedGlobals" {
                root_items.push(promote_struct_pub(trimmed));
            } else {
                root_items.push(item.to_owned());
            }
            continue;
        }

        if let Some(vtable_owner) = extract_vtable_static_target(after_attrs) {
            if movable_structs.contains(&vtable_owner) {
                component_defs
                    .entry(vtable_owner)
                    .or_default()
                    .push(item.to_owned());
                continue;
            }
            root_items.push(item.to_owned());
            continue;
        }

        if after_attrs.starts_with("impl ") || after_attrs.starts_with("impl<") {
            let key = impl_group_key(after_attrs);
            if key == "r#MainWindow" && is_inherent_impl(after_attrs) {
                for sub in split_inherent_impl_methods(item, MAX_IMPL_BYTES, false) {
                    packable_units.push((format!("impl_MainWindow_{}", packable_units.len()), sub));
                }
                continue;
            }
            if key != "SharedGlobals" && key.starts_with("Inner") && !global_inner_types.contains(&key)
            {
                if is_inherent_impl(after_attrs) {
                    let promoted = promote_inherent_fns(item);
                    if promoted.len() > MAX_IMPL_BYTES {
                        for sub in split_inherent_impl_methods(&promoted, MAX_IMPL_BYTES, false) {
                            packable_units.push((format!("{key}_m_{}", packable_units.len()), sub));
                        }
                    } else {
                        component_defs.entry(key).or_default().push(promoted);
                    }
                } else {
                    component_defs
                        .entry(key)
                        .or_default()
                        .push(item.to_owned());
                }
                continue;
            }
        }

        root_items.push(item.to_owned());
    }

    if component_defs.len() + packable_units.len() < TARGET_CHUNKS {
        write_if_changed(&dst_main_path, &source);
        return;
    }

    // Build packable units: each component's definition+vtables+trait-impls stay together in one chunk,
    // and we emit `pub use ui_part_NN::{InnerX, ...};` in `main.rs`.
    let mut all_units: Vec<(usize, String, Vec<String>, Vec<String>)> = Vec::new();
    for (name, items_vec) in component_defs {
        let bytes: usize = items_vec.iter().map(String::len).sum();
        all_units.push((bytes, name.clone(), items_vec, vec![name]));
    }
    for (key, code) in packable_units {
        all_units.push((code.len(), key, vec![code], Vec::new()));
    }

    // LPT greedy bin-packing so all chunks have balanced byte sizes.
    all_units.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut buckets: Vec<Vec<String>> = vec![Vec::new(); TARGET_CHUNKS];
    let mut bucket_exports: Vec<Vec<String>> = vec![Vec::new(); TARGET_CHUNKS];
    let mut bucket_sizes = vec![0usize; TARGET_CHUNKS];
    for (bytes, _key, group_items, exports) in all_units {
        let (bucket, _) = bucket_sizes
            .iter()
            .enumerate()
            .min_by_key(|&(_, &sz)| sz)
            .unwrap();
        bucket_sizes[bucket] += bytes;
        buckets[bucket].extend(group_items);
        bucket_exports[bucket].extend(exports);
    }

    let mod_root = layout_out.join("slint_generatedMainWindow");
    let chunks_dir = mod_root.join("ui_chunks");
    std::fs::create_dir_all(&chunks_dir).expect("create ui_chunks dir");

    let mut mod_decls = String::new();
    if !resource_items.is_empty() {
        let mut res_content = String::from(
            "#![allow(non_snake_case, non_upper_case_globals, dead_code, unused_imports, clippy::all)]\n",
        );
        for item in &resource_items {
            res_content.push_str(item);
            res_content.push('\n');
        }
        write_if_changed(&mod_root.join("ui_resources.rs"), &res_content);
        mod_decls.push_str(
            "#[path = \"ui_resources.rs\"] mod ui_resources;\npub use ui_resources::*;\n",
        );
    }

    let mut active_files = HashSet::new();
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
        if !bucket_exports[idx].is_empty() {
            bucket_exports[idx].sort();
            mod_decls.push_str(&format!(
                "#[allow(unused_imports)] pub use ui_part_{idx:02}::{{{}}};\n",
                bucket_exports[idx].join(", ")
            ));
        }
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
        rebuilt.push_str(&item);
        rebuilt.push('\n');
    }
    rebuilt.push_str(&mod_decls);
    rebuilt.push_str(&source[mod_close_idx..]);
    write_if_changed(&dst_main_path, &rebuilt);
    let _ = std::fs::remove_file(&src_main_path);
}

fn is_embedded_resource_item(after_attrs: &str) -> bool {
    let s = after_attrs
        .strip_prefix("pub ")
        .map(str::trim_start)
        .unwrap_or(after_attrs);
    s.starts_with("static SLINT_EMBEDDED_RESOURCE_")
}

fn promote_resource_pub(item: &str) -> String {
    let trimmed = item.trim_start();
    if trimmed.starts_with("pub static ") {
        trimmed.to_owned()
    } else if let Some(rest) = trimmed.strip_prefix("static ") {
        format!("pub static {rest}")
    } else {
        trimmed.to_owned()
    }
}

fn extract_struct_name(after_attrs: &str) -> Option<String> {
    let s = after_attrs
        .strip_prefix("pub ")
        .map(str::trim_start)
        .unwrap_or(after_attrs);
    let rest = s.strip_prefix("struct ")?.trim_start();
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '#')
        .collect();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

fn extract_vtable_static_target(after_attrs: &str) -> Option<String> {
    if !after_attrs.starts_with("const _") || !after_attrs.contains("ItemTreeVTable_static") {
        return None;
    }
    let idx = after_attrs.find("self :: ")? + "self :: ".len();
    let name: String = after_attrs[idx..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

/// Promote a struct and all its named fields to `pub` so sibling `ui_part_*` modules
/// and `main.rs` can access fields and `FIELD_OFFSETS` cleanly.
fn promote_struct_pub(item: &str) -> String {
    let Some(open) = item.find('{') else {
        return item.to_owned();
    };
    let Some(close) = item.rfind('}') else {
        return item.to_owned();
    };
    let header = &item[..open];
    let mut out = String::with_capacity(item.len() + 512);
    if let Some(pos) = header.find("struct ") {
        let before = header[..pos].trim_end();
        if before.ends_with("pub") {
            out.push_str(header);
        } else {
            out.push_str(&header[..pos]);
            out.push_str("pub ");
            out.push_str(&header[pos..]);
        }
    } else {
        out.push_str(header);
    }
    out.push('{');
    let fields_body = &item[open + 1..close];
    let bytes = fields_body.as_bytes();
    let mut i = 0usize;
    let mut depth = 0usize;
    let mut angle_depth = 0usize;
    let mut expect_field_start = true;
    while i < bytes.len() {
        if expect_field_start {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                out.push(bytes[i] as char);
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            if !fields_body[i..].starts_with("pub") {
                out.push_str("pub ");
            }
            expect_field_start = false;
            continue;
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => {
                depth += 1;
                out.push(bytes[i] as char);
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                out.push(bytes[i] as char);
                i += 1;
            }
            b'<' => {
                angle_depth += 1;
                out.push('<');
                i += 1;
            }
            b'>' => {
                angle_depth = angle_depth.saturating_sub(1);
                out.push('>');
                i += 1;
            }
            b',' if depth == 0 && angle_depth == 0 => {
                out.push(',');
                i += 1;
                expect_field_start = true;
            }
            _ => {
                let ch = fields_body[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out.push_str(&item[close..]);
    out
}

/// Split a large inherent `impl Type { fn a() {} fn b() {} ... }` into multiple
/// `impl Type { ... }` blocks capped around `max_bytes` so parallel codegen has no stragglers.
fn split_inherent_impl_methods(item: &str, max_bytes: usize, _unused: bool) -> Vec<String> {
    if item.len() <= max_bytes {
        return vec![item.to_owned()];
    }
    let Some(open) = item.find('{') else {
        return vec![item.to_owned()];
    };
    let Some(close) = item.rfind('}') else {
        return vec![item.to_owned()];
    };
    let header = item[..=open].trim();
    let body = &item[open + 1..close];
    let methods = split_top_level_items(body);
    if methods.len() <= 1 {
        return vec![item.to_owned()];
    }
    let mut chunks = Vec::new();
    let mut cur = String::with_capacity(max_bytes + 512);
    cur.push_str(header);
    cur.push('\n');
    for m in methods {
        if cur.len() > header.len() + 2 && cur.len() + m.len() > max_bytes {
            cur.push('}');
            chunks.push(cur);
            cur = String::with_capacity(max_bytes + 512);
            cur.push_str(header);
            cur.push('\n');
        }
        cur.push_str(m);
        cur.push('\n');
    }
    cur.push('}');
    chunks.push(cur);
    chunks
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
        if depth == 0
            && (rem.starts_with("fn ")
                || rem.starts_with("const fn ")
                || rem.starts_with("unsafe fn "))
        {
            let prev_is_ident =
                i > 0 && (bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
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

/// Split the body of `mod slint_generatedMainWindow` (or an inherent `impl`) into
/// top-level Rust items (each terminated at brace/bracket/paren depth 0 by `;` or closing `}`).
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
                    let mut j = i;
                    while j < bytes.len() && bytes[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    if j < bytes.len() && bytes[j] == b';' {
                        i = j + 1;
                    }
                    let slice = body[start..i].trim();
                    if !slice.is_empty() && slice != ";" {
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
