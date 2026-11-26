#![cfg(not(target_os = "windows"))]

use core_test_support::responses;
use core_test_support::test_codex_exec::test_codex_exec;
use serde_json::Value;
use serde_json::json;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exec_sends_pdf_and_prompt_in_the_same_message() -> anyhow::Result<()> {
    let test = test_codex_exec();
    let path = test.cwd_path().join("report.PDF");
    std::fs::write(&path, b"%PDF-1.7\n")?;
    let server = responses::start_mock_server().await;
    let response = responses::mount_sse_once(&server, responses::sse_completed("resp1")).await;

    test.cmd_with_server(&server)
        .arg("--skip-git-repo-check")
        .arg("--pdf")
        .arg(path)
        .arg("Summarize the report")
        .assert()
        .success();

    let input = response.single_request().inputs_of_type("message");
    let expected = json!([
        {
            "type": "input_file",
            "filename": "report.PDF",
            "file_data": "data:application/pdf;base64,JVBERi0xLjcK"
        },
        {"type": "input_text", "text": "Summarize the report"}
    ]);
    let messages = input.iter().filter(|item| item["role"] == "user");
    assert!(
        messages
            .filter_map(|item| item.get("content"))
            .any(|content: &Value| content == &expected)
    );
    Ok(())
}
