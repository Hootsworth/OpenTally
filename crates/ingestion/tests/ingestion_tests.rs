use ingestion::inspect_workbook;
use tempfile::TempDir;

#[test]
fn rejects_path_traversal_and_magic_mismatch() {
    let dir = TempDir::new().unwrap();
    let fake_xlsx = dir.path().join("fake.xlsx");
    std::fs::write(&fake_xlsx, b"not a zip archive").unwrap();
    let err = inspect_workbook(&fake_xlsx).unwrap_err();
    assert_eq!(err.code(), "ERR_MAGIC_MISMATCH_XLSX");

    let traversal = dir.path().join("../outside.csv");
    let err2 = inspect_workbook(&traversal).unwrap_err();
    assert_eq!(err2.code(), "ERR_PATH_TRAVERSAL");
}
