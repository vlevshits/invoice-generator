use crate::models::InvoicePayload;
use crate::templates;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

fn unique_temp_stem(prefix: &str) -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("{}_{}_{}", prefix, millis, seq)
}

pub fn format_currency_symbol(curr: &str) -> &str {
    match curr.to_uppercase().as_str() {
        "EUR" => "€",
        "USD" => "$",
        "GBP" => "£",
        "GEL" => "GEL ",
        _ => curr,
    }
}

pub fn escape_typst_str(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('#', "\\#")
        .replace('$', "\\$")
        .replace('[', "\\[")
        .replace(']', "\\]")
}

pub fn render_typst_template(payload: &InvoicePayload) -> String {
    let curr_sym = escape_typst_str(format_currency_symbol(&payload.currency));

    let mut items_typst = String::new();
    for item in &payload.items {
        let desc = escape_typst_str(&item.description);
        let unit = escape_typst_str(&item.unit);
        items_typst.push_str(&format!(
            "  [ {} ], [ {:.2} ({}) ], [ {}{:.2} ], [ {}{:.2} ],\n",
            desc, item.quantity, unit, curr_sym, item.unit_price, curr_sym, item.amount
        ));
    }

    let seller_name = escape_typst_str(&payload.seller_name);
    let seller_tax_id = escape_typst_str(&payload.seller_tax_id);
    let seller_address = escape_typst_str(&payload.seller_address);
    let seller_language = escape_typst_str(payload.seller_language.as_deref().unwrap_or(""));

    let buyer_name = escape_typst_str(&payload.buyer_name);
    let buyer_tax_id = escape_typst_str(&payload.buyer_tax_id);
    let buyer_director = payload.buyer_director.as_deref().unwrap_or("");
    let buyer_address = escape_typst_str(&payload.buyer_address);
    let buyer_language = escape_typst_str(payload.buyer_language.as_deref().unwrap_or(""));

    let bank_name = escape_typst_str(&payload.bank_name);
    let bank_beneficiary = escape_typst_str(&payload.bank_beneficiary);
    let bank_iban = escape_typst_str(&payload.bank_iban);
    let bank_swift = escape_typst_str(&payload.bank_swift);
    let intermediary_bank = payload.intermediary_bank.as_deref().unwrap_or("");
    let intermediary_swift = payload.intermediary_swift.as_deref().unwrap_or("");

    let notes = payload.notes.as_deref().unwrap_or("");
    let amount_in_words = escape_typst_str(&payload.amount_in_words);
    let due_date_typst = payload.due_date.as_deref().unwrap_or("");

    let director_typst = if !buyer_director.trim().is_empty() {
        format!("Director / Rep: {}", escape_typst_str(buyer_director))
    } else {
        String::new()
    };

    let intermediary_typst = if !intermediary_bank.trim().is_empty() {
        format!(
            "Intermediary Bank: {} \\\n        Intermediary SWIFT: #raw(\"{}\")",
            escape_typst_str(intermediary_bank),
            escape_typst_str(intermediary_swift)
        )
    } else {
        String::new()
    };

    let notes_typst = if !notes.trim().is_empty() {
        format!(
            "#v(10pt)\n#text(size: 8pt, fill: rgb(\"64748b\"))[*Notes / Terms:* {}]",
            escape_typst_str(notes)
        )
    } else {
        String::new()
    };

    let template_source = payload
        .custom_typst_template
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| templates::builtin_templates()[0].typst_markup.clone());

    template_source
        .replace("{{seller_name}}", &seller_name)
        .replace("{{seller_tax_id}}", &seller_tax_id)
        .replace("{{seller_address}}", &seller_address)
        .replace("{{seller_language}}", &seller_language)
        .replace("{{invoice_number}}", &escape_typst_str(&payload.invoice_number))
        .replace("{{issue_date}}", &escape_typst_str(&payload.issue_date))
        .replace("{{due_date}}", &escape_typst_str(due_date_typst))
        .replace("{{buyer_name}}", &buyer_name)
        .replace("{{buyer_tax_id}}", &buyer_tax_id)
        .replace("{{buyer_director}}", &director_typst)
        .replace("{{buyer_address}}", &buyer_address)
        .replace("{{buyer_language}}", &buyer_language)
        .replace("{{bank_name}}", &bank_name)
        .replace("{{bank_beneficiary}}", &bank_beneficiary)
        .replace("{{bank_iban}}", &bank_iban)
        .replace("{{bank_swift}}", &bank_swift)
        .replace("{{intermediary_info}}", &intermediary_typst)
        .replace("{{items_table_rows}}", &items_typst)
        .replace("{{currency_symbol}}", &curr_sym)
        .replace("{{currency}}", &escape_typst_str(&payload.currency))
        .replace("{{total_amount}}", &format!("{:.2}", payload.total_amount))
        .replace("{{amount_in_words}}", &amount_in_words)
        .replace("{{notes}}", &notes_typst)
}

pub fn get_typst_command() -> Command {
    let exe_name = if cfg!(windows) { "typst.exe" } else { "typst" };

    if let Ok(exe_path) = std::env::current_exe() {
        if let Some(exe_dir) = exe_path.parent() {
            let candidates = [
                exe_dir.join("bin").join(exe_name),
                exe_dir.join(exe_name),
                exe_dir.join("..").join("Resources").join("bin").join(exe_name),
                exe_dir.join("..").join("Resources").join(exe_name),
            ];
            for candidate in candidates {
                if candidate.exists() {
                    return Command::new(candidate);
                }
            }
        }
    }

    let local_bin = PathBuf::from("bin").join(exe_name);
    if local_bin.exists() {
        return Command::new(local_bin);
    }

    if let Ok(output) = Command::new(exe_name).arg("--version").output() {
        if output.status.success() {
            return Command::new(exe_name);
        }
    }

    let system_candidates = [
        "/opt/homebrew/bin/typst",
        "/usr/local/bin/typst",
        "/usr/bin/typst",
        "/bin/typst",
        "C:\\Program Files\\typst\\typst.exe",
    ];
    for path in system_candidates {
        if Path::new(path).exists() {
            return Command::new(path);
        }
    }

    if let Ok(home) = std::env::var("HOME") {
        let cargo_path = PathBuf::from(home).join(".cargo/bin/typst");
        if cargo_path.exists() {
            return Command::new(cargo_path);
        }
    }

    if let Ok(userprofile) = std::env::var("USERPROFILE") {
        let cargo_path_win = PathBuf::from(userprofile).join(".cargo\\bin\\typst.exe");
        if cargo_path_win.exists() {
            return Command::new(cargo_path_win);
        }
    }

    Command::new(exe_name)
}

/// Ensures the target path ends with `.pdf` without stripping dots inside a custom filename
/// (e.g. `Invoice_2026.12.15-01` -> `Invoice_2026.12.15-01.pdf`).
pub fn normalize_pdf_path(path: PathBuf) -> PathBuf {
    let Some(file_name) = path.file_name() else {
        return path;
    };
    let name_lossy = file_name.to_string_lossy();
    if name_lossy.to_lowercase().ends_with(".pdf") {
        return path;
    }

    let mut new_name = OsString::from(file_name);
    new_name.push(".pdf");
    match path.parent() {
        Some(parent) => parent.join(new_name),
        None => PathBuf::from(new_name),
    }
}

pub fn generate_pdf(payload: &InvoicePayload, target_path: &Path) -> Result<PathBuf, String> {
    let final_pdf_path = normalize_pdf_path(target_path.to_path_buf());
    if let Some(parent) = final_pdf_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create output directory {:?}: {}", parent, e))?;
        }
    }

    let temp_dir = std::env::temp_dir();
    let stem = unique_temp_stem("invoice_pdf");
    let temp_typ_path = temp_dir.join(format!("{}.typ", stem));

    let typst_content = render_typst_template(payload);
    fs::write(&temp_typ_path, typst_content).map_err(|e| e.to_string())?;

    let output = get_typst_command()
        .arg("compile")
        .arg(&temp_typ_path)
        .arg(&final_pdf_path)
        .output()
        .map_err(|e| {
            let _ = fs::remove_file(&temp_typ_path);
            format!(
                "Failed to execute typst CLI: {}. Please ensure typst is installed.",
                e
            )
        })?;

    let _ = fs::remove_file(&temp_typ_path);

    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Typst compilation error: {}", err_msg));
    }

    Ok(final_pdf_path)
}

pub fn compile_preview_pngs(payload: &InvoicePayload) -> Result<Vec<Vec<u8>>, String> {
    let temp_dir = std::env::temp_dir();
    let stem = unique_temp_stem("invoice_preview");
    let temp_typ_path = temp_dir.join(format!("{}.typ", stem));
    let output_pattern = temp_dir.join(format!("{}_{{p}}.png", stem));

    let typst_content = render_typst_template(payload);
    fs::write(&temp_typ_path, typst_content).map_err(|e| e.to_string())?;

    let output = get_typst_command()
        .arg("compile")
        .arg("--format")
        .arg("png")
        .arg("--ppi")
        .arg("144")
        .arg(&temp_typ_path)
        .arg(&output_pattern)
        .output()
        .map_err(|e| {
            let _ = fs::remove_file(&temp_typ_path);
            format!(
                "Failed to execute typst CLI: {}. Please ensure typst is installed.",
                e
            )
        })?;

    let _ = fs::remove_file(&temp_typ_path);

    if !output.status.success() {
        let err_msg = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Typst compilation error: {}", err_msg));
    }

    let prefix = format!("{}_", stem);
    let mut page_files: Vec<(u32, PathBuf)> = Vec::new();
    if let Ok(entries) = fs::read_dir(&temp_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if let Some(rest) = name.strip_prefix(&prefix) {
                    if let Some(num_str) = rest.strip_suffix(".png") {
                        if let Ok(page_num) = num_str.parse::<u32>() {
                            page_files.push((page_num, path));
                        }
                    }
                }
            }
        }
    }

    page_files.sort_by_key(|(page, _)| *page);

    let mut pages = Vec::with_capacity(page_files.len());
    for (_, path) in page_files {
        let bytes = fs::read(&path)
            .map_err(|e| format!("Failed to read compiled preview PNG: {}", e))?;
        let _ = fs::remove_file(&path);
        pages.push(bytes);
    }

    if pages.is_empty() {
        return Err("Typst compiled with 0 preview pages.".to_string());
    }

    Ok(pages)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::InvoiceItemPayload;

    fn sample_payload() -> InvoicePayload {
        InvoicePayload {
            invoice_number: "INV-2026.12.15-01".to_string(),
            issue_date: "2026-12-15".to_string(),
            due_date: Some("2026-12-30".to_string()),
            seller_name: "Teknos LLC".to_string(),
            seller_tax_id: "123456789".to_string(),
            seller_address: "Tbilisi, Georgia".to_string(),
            seller_language: Some("EN".to_string()),
            buyer_name: "Acme Corp".to_string(),
            buyer_tax_id: "987654321".to_string(),
            buyer_director: Some("Jane Doe".to_string()),
            buyer_address: "100 Market St".to_string(),
            buyer_language: Some("EN".to_string()),
            bank_account_label: "Main USD".to_string(),
            bank_beneficiary: "Teknos LLC".to_string(),
            bank_name: "Bank of Georgia".to_string(),
            bank_address: None,
            bank_iban: "GE29BG0000000123456789".to_string(),
            bank_swift: "BAGAGE22".to_string(),
            intermediary_bank: None,
            intermediary_swift: None,
            currency: "USD".to_string(),
            total_amount: 1250.0,
            amount_in_words: "One thousand two hundred fifty USD".to_string(),
            notes: Some("Thank you".to_string()),
            custom_typst_template: None,
            items: vec![InvoiceItemPayload {
                description: "Consulting #1".to_string(),
                unit: "Hours".to_string(),
                unit_price: 125.0,
                quantity: 10.0,
                amount: 1250.0,
            }],
        }
    }

    #[test]
    fn normalize_pdf_path_preserves_dots_in_custom_filename() {
        let p1 = normalize_pdf_path(PathBuf::from("/tmp/My_Custom.2026.12.15"));
        assert_eq!(p1, PathBuf::from("/tmp/My_Custom.2026.12.15.pdf"));

        let p2 = normalize_pdf_path(PathBuf::from("/tmp/AlreadyNamed.PDF"));
        assert_eq!(p2, PathBuf::from("/tmp/AlreadyNamed.PDF"));

        let p3 = normalize_pdf_path(PathBuf::from("/tmp/client_custom_invoice"));
        assert_eq!(p3, PathBuf::from("/tmp/client_custom_invoice.pdf"));
    }

    #[test]
    fn renders_default_and_custom_templates() {
        let payload = sample_payload();
        let markup = render_typst_template(&payload);
        assert!(markup.contains("Teknos LLC"));
        assert!(markup.contains("Consulting \\#1"));
        assert!(markup.contains("$1250.00"));
    }

    #[test]
    fn generates_pdf_and_png_preview_at_custom_path() {
        let payload = sample_payload();
        let out_dir = std::env::temp_dir().join(unique_temp_stem("inv_test_out"));
        let custom_target = out_dir.join("Custom_Name.v2.final");

        let saved = generate_pdf(&payload, &custom_target).expect("generate pdf");
        assert_eq!(saved, out_dir.join("Custom_Name.v2.final.pdf"));
        assert!(saved.exists());
        assert!(fs::metadata(&saved).unwrap().len() > 100);

        let pngs = compile_preview_pngs(&payload).expect("compile png previews");
        assert!(!pngs.is_empty());
        assert!(pngs[0].starts_with(&[0x89, b'P', b'N', b'G']));

        let _ = fs::remove_dir_all(&out_dir);
    }
}
