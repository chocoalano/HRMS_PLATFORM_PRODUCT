pub mod backup;
pub mod pdf;
pub mod spreadsheet;
pub mod vault;
pub mod watermark;

#[cfg(test)]
mod tests {
    mod backup_tests;
    mod pdf_tests;
    mod vault_tests;
    mod watermark_tests;
}
