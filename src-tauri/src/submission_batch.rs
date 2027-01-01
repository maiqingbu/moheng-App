//! S3-4 offline batch export with submission-checklist linkage.
//!
//! Reuses the existing `export::create_export` pipeline for every selected
//! work and projects the existing signing submission checklist from the
//! production center. No new tables, migrations, engines, or error codes are
//! introduced; the batch manifest is a local JSON file next to the exported
//! books.

use crate::commands::{self, KernelState};
use crate::export::{create_export, validate_output_dir, ExportReceipt};
use crate::project_db::ManagerError;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

pub const SUBMISSION_BATCH_SCHEMA: &str = "submission-batch.r1";

const MAX_BATCH_PROJECTS: usize = 20;

fn batch_export_failure_reason(error: &ManagerError) -> String {
    if let ManagerError::ProjectCommand(message) = error {
        let message = message.trim();
        let code = message
            .split_once(':')
            .map(|(head, _)| head.trim())
            .unwrap_or(message);
        return match code {
            "NO_CURRENT_FINAL_CHAPTERS" => "导出未完成：作品还没有正式提交的章节。".to_string(),
            "EXPORT_IO_ERROR" => {
                "导出未完成：写入导出文件失败，请检查磁盘空间与导出目录权限。".to_string()
            }
            "EXPORT_PATH_INVALID" => {
                "导出未完成：导出目录无效或不可写，请重新选择目录。".to_string()
            }
            "EXPORT_ALREADY_RUNNING" => {
                "导出未完成：该作品已有导出任务在进行，请稍后重试。".to_string()
            }
            "EXPORT_FINALIZE_FAILED" => {
                "导出未完成：导出文件无法写入目标目录，请检查导出目录。".to_string()
            }
            "EXPORT_SOURCE_CHANGED" => {
                "导出未完成：导出期间作品正文发生变化，请重试批量导出。".to_string()
            }
            "EXPORT_SECURITY_SCAN_FAILED" => {
                "导出未完成：安全扫描未通过，请到写作页查看具体原因。".to_string()
            }
            "EXPORT_CHUNK_BOUND_EXCEEDED" => {
                "导出未完成：正文超出导出分块限制，请到写作页查看具体原因。".to_string()
            }
            "EXPORT_SCOPE_MISMATCH" => {
                "导出未完成：导出范围与当前正式版本不一致，请重新打开写作页刷新后重试。"
                    .to_string()
            }
            "RETRYABLE_MAINTENANCE_ERROR" => {
                "导出未完成：作品正在维护或恢复，请稍后重试。".to_string()
            }
            _ => format!("导出未完成（{code}），请重试或到写作页查看详情。"),
        };
    }
    match error {
        ManagerError::ProjectNotFound => "导出未完成：作品不在当前作品库中。".to_string(),
        ManagerError::ProjectBusy => "导出未完成：作品正忙，请稍后重试。".to_string(),
        _ => "导出未完成：读取作品失败，请稍后重试或先打开该作品检查状态。".to_string(),
    }
}

fn parse_project_ids(request: &Value) -> Result<Vec<String>, String> {
    let items = request
        .get("projectIds")
        .and_then(Value::as_array)
        .ok_or_else(|| "批量导出缺少作品列表。".to_string())?;
    if items.is_empty() {
        return Err("至少选择一部作品进行批量导出。".to_string());
    }
    if items.len() > MAX_BATCH_PROJECTS {
        return Err(format!("一次最多批量导出 {MAX_BATCH_PROJECTS} 部作品。"));
    }
    let mut seen = std::collections::HashSet::new();
    let mut ids = Vec::new();
    for value in items {
        let Some(id) = value
            .as_str()
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_owned)
        else {
            return Err("批量导出项缺少有效的作品编号。".to_string());
        };
        if seen.insert(id.clone()) {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn summarize_submission(receipt: &ExportReceipt, checklist: Option<&Value>) -> Value {
    let exported_chapters = receipt.chapters.len() as i64;
    let exported_words = receipt.source_character_count as i64;
    let Some(checklist) = checklist else {
        return json!({
            "available": false,
            "committedChapters": null,
            "committedWords": null,
            "exportedChapters": exported_chapters,
            "exportedWords": exported_words,
            "chaptersMatch": false,
            "wordsMatch": false,
            "consistent": false,
            "platforms": [],
            "note": "暂无投稿清单，请先在写作页完成开篇评估与平台核对。",
        });
    };
    let committed_chapters = checklist
        .get("committedChapters")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let committed_words = checklist
        .get("committedWords")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let chapters_match = committed_chapters == exported_chapters;
    let words_match = committed_words == exported_words;
    let platforms = checklist
        .get("platforms")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .map(|platform| {
                    let words_item = platform
                        .get("items")
                        .and_then(Value::as_array)
                        .and_then(|items| {
                            items.iter().find(|item| item.get("id").and_then(Value::as_str) == Some("submission-words"))
                        });
                    let minimum_words = words_item
                        .and_then(|item| item.get("minimumWords"))
                        .and_then(Value::as_i64);
                    let checklist_words = words_item
                        .and_then(|item| item.get("currentWords"))
                        .and_then(Value::as_i64);
                    let meets_word_gate = minimum_words
                        .map(|minimum| exported_words >= minimum)
                        .unwrap_or(true);
                    let meets_chapter_gate = exported_chapters >= 3;
                    let checklist_ready = platform
                        .get("ready")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    let consistent = chapters_match && words_match;
                    json!({
                        "platformId": platform.get("platformId").cloned().unwrap_or(Value::Null),
                        "displayName": platform.get("displayName").cloned().unwrap_or(Value::Null),
                        "mainstream": platform.get("mainstream").and_then(Value::as_bool).unwrap_or(false),
                        "minimumWords": minimum_words,
                        "checklistWords": checklist_words,
                        "exportedWords": exported_words,
                        "exportedChapters": exported_chapters,
                        "missingWords": minimum_words
                            .map(|minimum| (minimum - exported_words).max(0))
                            .unwrap_or(0),
                        "meetsWordGate": meets_word_gate,
                        "meetsChapterGate": meets_chapter_gate,
                        "checklistReady": checklist_ready,
                        "wordsMatch": words_match,
                        "chaptersMatch": chapters_match,
                        "consistent": consistent,
                        "readyForSubmission": checklist_ready && meets_word_gate && meets_chapter_gate && consistent,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    json!({
        "available": true,
        "committedChapters": committed_chapters,
        "committedWords": committed_words,
        "exportedChapters": exported_chapters,
        "exportedWords": exported_words,
        "chaptersMatch": chapters_match,
        "wordsMatch": words_match,
        "consistent": chapters_match && words_match,
        "platforms": platforms,
        "note": if chapters_match && words_match {
            checklist.get("note").and_then(Value::as_str).unwrap_or("导出章节数与字数和投稿清单一致。")
        } else {
            "导出结果与投稿清单不一致，请先重新打开写作页刷新清单后再导出。"
        },
    })
}

fn batch_report(mut manifest: Value, bytes: &[u8], path: &Path) -> Value {
    manifest["manifestPath"] = json!(path.to_string_lossy());
    manifest["manifestSha256"] = json!(format!("{:x}", Sha256::digest(bytes)));
    manifest
}

pub fn export_submission_batch_impl(state: &KernelState, request: &Value) -> Result<Value, String> {
    let request_id = request
        .get("requestId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty() && value.chars().count() <= 200)
        .ok_or_else(|| "批量导出缺少有效请求编号。".to_string())?
        .to_owned();
    let project_ids = parse_project_ids(request)?;
    let output_dir = request
        .get("outputDir")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "请先选择批量导出位置。".to_string())?;
    let output_root = validate_output_dir(Path::new(output_dir))
        .map_err(|_| "EXPORT_PATH_INVALID".to_string())?;
    let key = format!("{:x}", Sha256::digest(request_id.as_bytes()));
    let manifest_path = output_root.join(format!("submission-batch-{key}.json"));
    let lock_path = output_root.join(format!(".submission-batch-{key}.lock"));
    let batch_lock = fs::OpenOptions::new()
        .read(true).write(true).create(true).truncate(false)
        .open(lock_path).map_err(|_| "EXPORT_IO_ERROR".to_string())?;
    // Keep the lock inode stable so concurrent replays always serialize.
    batch_lock.lock().map_err(|_| "EXPORT_IO_ERROR".to_string())?;
    match fs::read(&manifest_path) {
        Ok(bytes) => {
            let manifest: Value = serde_json::from_slice(&bytes).map_err(|_| "EXPORT_IO_ERROR".to_string())?;
            if manifest["schema"] != SUBMISSION_BATCH_SCHEMA || manifest["requestId"] != request_id
                || manifest["projectIds"] != json!(project_ids)
            {
                return Err("IDEMPOTENCY_CONFLICT".into());
            }
            return Ok(batch_report(manifest, &bytes, &manifest_path));
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(_) => return Err("EXPORT_IO_ERROR".into()),
    }
    let requested_at = request
        .get("requestedAt")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(crate::autopilot::queue::current_utc_timestamp);
    let library = commands::query_project_library_impl(state)
        .map_err(|error| format!("提交批次无法读取作品库：{error}"))?;
    let entries: Vec<Value> = library
        .get("projects")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();

    let mut items = Vec::new();
    let mut exported_count = 0usize;
    for project_id in &project_ids {
        let entry = entries
            .iter()
            .find(|entry| entry.get("id").and_then(Value::as_str) == Some(project_id.as_str()));
        let title = entry
            .and_then(|entry| entry.get("title").and_then(Value::as_str))
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .unwrap_or("未命名作品")
            .to_owned();
        if entry.is_none()
            || entry.and_then(|entry| entry.get("lifecycle").and_then(Value::as_str)) != Some("ACTIVE")
            || entry.and_then(|entry| entry.get("operational").and_then(Value::as_bool)) == Some(false)
        {
            items.push(json!({
                "projectId": project_id,
                "title": title,
                "status": "FAILED",
                "reason": "作品不在当前作品库、已归档或暂不可读取，未执行导出。",
            }));
            continue;
        }
        let project_dir = match state.paths.project_dir(project_id) {
            Ok(dir) => dir,
            Err(_) => {
                items.push(json!({
                    "projectId": project_id,
                    "title": title,
                    "status": "FAILED",
                    "reason": "作品目录不可用，未执行导出。",
                }));
                continue;
            }
        };
        let exported = state.manager.with_read_connection(
            project_id,
            &requested_at,
            |connection| {
                create_export(
                    connection,
                    &project_dir,
                    project_id,
                    &request_id,
                    "TXT",
                    None,
                    Some(&output_root),
                )
                .map_err(ManagerError::ProjectCommand)
            },
        );
        let receipt = match exported {
            Ok(receipt) => receipt,
            Err(error) => {
                items.push(json!({
                    "projectId": project_id,
                    "title": title,
                    "status": "FAILED",
                    "reason": batch_export_failure_reason(&error),
                }));
                continue;
            }
        };
        let checklist = commands::query_production_center_impl(
            state,
            json!({"projectId": project_id, "scope": "PROJECT"}),
        )
        .ok()
        .and_then(|projection| projection.pointer("/signing/submissionChecklist").cloned());
        let submission = summarize_submission(&receipt, checklist.as_ref());
        let export_value = serde_json::to_value(&receipt)
            .map_err(|_| "EXPORT_RECEIPT_SERIALIZE_FAILED".to_string())?;
        exported_count += 1;
        items.push(json!({
            "projectId": project_id,
            "title": title,
            "status": "EXPORTED",
            "export": export_value,
            "submission": submission,
        }));
    }
    let failed_count = items
        .iter()
        .filter(|item| item.get("status").and_then(Value::as_str) == Some("FAILED"))
        .count();
    let status = if failed_count == 0 {
        "COMPLETED"
    } else if exported_count > 0 {
        "PARTIAL"
    } else {
        "FAILED"
    };
    let manifest = json!({
        "schema": SUBMISSION_BATCH_SCHEMA,
        "source": "EXISTING_EXPORT_AND_SUBMISSION_PROJECTIONS",
        "requestId": request_id,
        "projectIds": project_ids,
        "requestedAt": requested_at,
        "outputDir": output_root.to_string_lossy(),
        "status": status,
        "items": items,
        "exportedCount": exported_count,
        "failedCount": failed_count,
    });
    let writing_path = output_root.join(format!(".submission-batch-{key}.writing"));
    let mut bytes = serde_json::to_vec_pretty(&manifest)
        .map_err(|_| "EXPORT_MANIFEST_SERIALIZE_FAILED".to_string())?;
    bytes.push(b'\n');
    let write_result = (|| -> std::io::Result<()> {
        let mut file = fs::File::create(&writing_path)?;
        file.write_all(&bytes)?;
        file.sync_all()
    })();
    if write_result.is_err() {
        let _ = fs::remove_file(&writing_path);
        return Err("EXPORT_IO_ERROR".into());
    }
    if fs::rename(&writing_path, &manifest_path).is_err() {
        let _ = fs::remove_file(&writing_path);
        return Err("EXPORT_FINALIZE_FAILED".into());
    }
    Ok(batch_report(manifest, &bytes, &manifest_path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rv15c_batch_export_failure_reason_keeps_actionable_codes() {
        let missing = batch_export_failure_reason(&ManagerError::ProjectCommand(
            "NO_CURRENT_FINAL_CHAPTERS".into(),
        ));
        assert!(missing.contains("没有正式提交的章节"), "{missing}");
        for (code, expected) in [
            ("EXPORT_IO_ERROR", "磁盘空间"),
            ("EXPORT_PATH_INVALID", "导出目录无效"),
            ("EXPORT_ALREADY_RUNNING", "已有导出任务"),
            ("EXPORT_FINALIZE_FAILED", "目标目录"),
            ("EXPORT_SOURCE_CHANGED", "正文发生变化"),
            ("EXPORT_SECURITY_SCAN_FAILED", "安全扫描"),
            ("EXPORT_CHUNK_BOUND_EXCEEDED", "分块限制"),
            ("EXPORT_SCOPE_MISMATCH", "正式版本"),
            ("RETRYABLE_MAINTENANCE_ERROR: project reader gate is closed", "维护或恢复"),
        ] {
            let reason = batch_export_failure_reason(&ManagerError::ProjectCommand(code.into()));
            assert!(reason.contains(expected), "{code} -> {reason}");
            assert!(!reason.contains("没有正式提交的章节"), "{code} -> {reason}");
        }
        assert!(batch_export_failure_reason(&ManagerError::ProjectBusy).contains("正忙"));
        assert!(batch_export_failure_reason(&ManagerError::ProjectNotFound).contains("不在当前作品库"));
        let unknown = batch_export_failure_reason(&ManagerError::ProjectCommand("EXPORT_NEW_CODE".into()));
        assert!(unknown.contains("EXPORT_NEW_CODE"), "{unknown}");
    }

    fn receipt(chapters: usize, source_chars: u64) -> ExportReceipt {
        ExportReceipt {
            schema: "export-receipt.r1".into(),
            status: "COMPLETED".into(),
            receipt_id: "r".into(),
            request_id: "req".into(),
            project_id: "p".into(),
            format: "TXT".into(),
            volume_id: None,
            file_name: "book.txt".into(),
            final_path: "/tmp/book.txt".into(),
            created_at_epoch_ms: 1,
            elapsed_ms: 1,
            source_project_revision: 1,
            chapters: (0..chapters)
                .map(|index| crate::export::ExportChapterRef {
                    chapter_id: format!("c{index}"),
                    chapter_number: index as u64 + 1,
                    title: format!("第{}章", index + 1),
                    artifact_id: format!("a{index}"),
                    version: 1,
                    payload_hash: "hash".into(),
                    character_count: 100,
                })
                .collect(),
            source_character_count: source_chars,
            output_character_count: source_chars,
            output_byte_count: source_chars,
            sha256: "sha".into(),
            max_chunk_characters: 1,
            max_working_buffer_bytes: 1,
        }
    }

    fn checklist(chapters: i64, words: i64, minimum: i64, ready: bool) -> Value {
        json!({
            "committedChapters": chapters,
            "committedWords": words,
            "platforms": [{
                "platformId": "qidian",
                "displayName": "起点",
                "mainstream": true,
                "ready": ready,
                "items": [
                    {"id":"submission-words","minimumWords": minimum,"currentWords": words,"status":"PASS"}
                ]
            }]
        })
    }

    #[test]
    fn s3_4_submission_summary_matches_checklist_and_gates_platform() {
        let summary = summarize_submission(
            &receipt(3, 20000),
            Some(&checklist(3, 20000, 20000, true)),
        );
        assert_eq!(summary["available"], true);
        assert_eq!(summary["consistent"], true);
        assert_eq!(summary["chaptersMatch"], true);
        assert_eq!(summary["wordsMatch"], true);
        let platform = &summary["platforms"][0];
        assert_eq!(platform["meetsWordGate"], true);
        assert_eq!(platform["meetsChapterGate"], true);
        assert_eq!(platform["consistent"], true);
        assert_eq!(platform["readyForSubmission"], true);
        assert_eq!(platform["missingWords"], 0);
    }

    #[test]
    fn s3_4_submission_summary_flags_mismatch_and_word_gap() {
        let summary = summarize_submission(
            &receipt(2, 18000),
            Some(&checklist(3, 20000, 24000, false)),
        );
        assert_eq!(summary["consistent"], false);
        assert_eq!(summary["chaptersMatch"], false);
        assert_eq!(summary["wordsMatch"], false);
        let platform = &summary["platforms"][0];
        assert_eq!(platform["meetsWordGate"], false);
        assert_eq!(platform["meetsChapterGate"], false);
        assert_eq!(platform["readyForSubmission"], false);
        assert_eq!(platform["missingWords"], 6000);

        let missing = summarize_submission(&receipt(1, 1000), None);
        assert_eq!(missing["available"], false);
        assert_eq!(missing["consistent"], false);
        assert_eq!(missing["platforms"].as_array().unwrap().len(), 0);
    }
}
