//! Attachment bookkeeping for the chat composer, including local attachment placeholders,
//! remote-image rows, and keyboard selection over those rows.

use std::collections::HashSet;
use std::path::PathBuf;

use crossterm::event::KeyCode;
use crossterm::event::KeyEvent;
use crossterm::event::KeyEventKind;
use crossterm::event::KeyModifiers;
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::InputResult;
use crate::bottom_pane::AttachmentLabels;
use crate::bottom_pane::LocalAttachment;
use crate::bottom_pane::textarea::TextArea;
use codex_protocol::models::local_image_label_text;
use codex_protocol::user_input::TextElement;

#[derive(Debug, Default)]
pub(super) struct AttachmentState {
    pub(super) local_attachments: Vec<LocalAttachment>,
    pub(super) remote_image_urls: Vec<String>,
    pub(super) selected_remote_image_index: Option<usize>,
}

impl AttachmentState {
    pub(super) fn is_empty(&self) -> bool {
        self.local_attachments.is_empty() && self.remote_image_urls.is_empty()
    }

    pub(super) fn local_attachment_paths(&self) -> Vec<PathBuf> {
        self.local_attachments
            .iter()
            .map(|image| image.path.clone())
            .collect()
    }

    pub(super) fn set_remote_image_urls(&mut self, urls: Vec<String>, textarea: &mut TextArea) {
        self.remote_image_urls = urls;
        self.selected_remote_image_index = None;
        self.relabel_local_attachments(textarea);
    }

    pub(super) fn remote_image_urls(&self) -> Vec<String> {
        self.remote_image_urls.clone()
    }

    pub(super) fn take_remote_image_urls(&mut self, textarea: &mut TextArea) -> Vec<String> {
        let urls = std::mem::take(&mut self.remote_image_urls);
        self.selected_remote_image_index = None;
        self.relabel_local_attachments(textarea);
        urls
    }

    pub(super) fn clear_remote_image_urls(&mut self) {
        self.remote_image_urls.clear();
        self.selected_remote_image_index = None;
    }

    pub(super) fn reset_local_attachments(
        &mut self,
        local_attachment_paths: Vec<PathBuf>,
        textarea: &mut TextArea,
    ) {
        self.local_attachments.clear();
        let mut labels = AttachmentLabels::new(self.remote_image_urls.len());
        self.local_attachments
            .extend(
                local_attachment_paths
                    .into_iter()
                    .map(|path| LocalAttachment {
                        placeholder: labels.next(&path),
                        path,
                    }),
            );
        self.selected_remote_image_index = None;
        self.relabel_local_attachments(textarea);
    }

    pub(super) fn attach_local_file(&mut self, textarea: &mut TextArea, path: PathBuf) {
        let placeholder = self.next_label(&path);
        textarea.insert_element(&placeholder);
        self.local_attachments
            .push(LocalAttachment { placeholder, path });
    }

    pub(super) fn next_label(&self, path: &std::path::Path) -> String {
        let is_pdf = codex_user_input::is_pdf_path(path);
        let count = self
            .local_attachments
            .iter()
            .filter(|attachment| codex_user_input::is_pdf_path(&attachment.path) == is_pdf)
            .count();
        if is_pdf {
            crate::bottom_pane::pdf_label(count + 1)
        } else {
            local_image_label_text(self.remote_image_urls.len() + count + 1)
        }
    }

    pub(super) fn prune_local_attachments_for_submission(
        &mut self,
        text: &str,
        text_elements: &[TextElement],
    ) {
        if self.local_attachments.is_empty() {
            return;
        }

        let attachment_placeholders: HashSet<&str> = text_elements
            .iter()
            .filter_map(|element| element.placeholder(text))
            .collect();
        self.local_attachments
            .retain(|attachment| attachment_placeholders.contains(attachment.placeholder.as_str()));
    }

    #[cfg(test)]
    pub(super) fn take_recent_submission_attachments(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.local_attachments)
            .into_iter()
            .map(|image| image.path)
            .collect()
    }

    pub(super) fn remote_image_lines(&self) -> Vec<Line<'static>> {
        self.remote_image_urls
            .iter()
            .enumerate()
            .map(|(index, _)| {
                let label = local_image_label_text(index + 1);
                if self.selected_remote_image_index == Some(index) {
                    label.cyan().reversed().into()
                } else {
                    label.cyan().into()
                }
            })
            .collect()
    }

    pub(super) fn clear_remote_image_selection(&mut self) {
        self.selected_remote_image_index = None;
    }

    pub(super) fn handle_remote_image_selection_key(
        &mut self,
        key_event: &KeyEvent,
        textarea: &mut TextArea,
    ) -> Option<(InputResult, bool)> {
        if self.remote_image_urls.is_empty()
            || key_event.modifiers != KeyModifiers::NONE
            || key_event.kind != KeyEventKind::Press
        {
            return None;
        }

        match key_event.code {
            KeyCode::Up => {
                if let Some(selected) = self.selected_remote_image_index {
                    self.selected_remote_image_index = Some(selected.saturating_sub(1));
                    Some((InputResult::None, true))
                } else if textarea.cursor() == 0 {
                    self.selected_remote_image_index = Some(self.remote_image_urls.len() - 1);
                    Some((InputResult::None, true))
                } else {
                    None
                }
            }
            KeyCode::Down => {
                if let Some(selected) = self.selected_remote_image_index {
                    if selected + 1 < self.remote_image_urls.len() {
                        self.selected_remote_image_index = Some(selected + 1);
                    } else {
                        self.clear_remote_image_selection();
                    }
                    Some((InputResult::None, true))
                } else {
                    None
                }
            }
            KeyCode::Delete | KeyCode::Backspace => {
                if let Some(selected) = self.selected_remote_image_index {
                    self.remove_selected_remote_image(selected, textarea);
                    Some((InputResult::None, true))
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    pub(super) fn remove_deleted_local_placeholders(
        &mut self,
        removed_payloads: &[String],
        textarea: &mut TextArea,
    ) -> bool {
        let previous_len = self.local_attachments.len();
        self.local_attachments.retain(|image| {
            !removed_payloads
                .iter()
                .any(|payload| payload == &image.placeholder)
        });
        let removed_any = self.local_attachments.len() != previous_len;
        if removed_any {
            self.relabel_local_attachments(textarea);
        }
        removed_any
    }

    pub(super) fn relabel_local_attachments(&mut self, textarea: &mut TextArea) {
        let mut labels = AttachmentLabels::new(self.remote_image_urls.len());
        for attachment in &mut self.local_attachments {
            let expected = labels.next(&attachment.path);
            if attachment.placeholder == expected {
                continue;
            }

            let current = std::mem::replace(&mut attachment.placeholder, expected.clone());
            let _renamed = textarea.replace_element_payload(&current, &expected);
        }
    }

    fn remove_selected_remote_image(&mut self, selected_index: usize, textarea: &mut TextArea) {
        if selected_index >= self.remote_image_urls.len() {
            self.clear_remote_image_selection();
            return;
        }

        self.remote_image_urls.remove(selected_index);
        self.selected_remote_image_index = if self.remote_image_urls.is_empty() {
            None
        } else {
            Some(selected_index.min(self.remote_image_urls.len() - 1))
        };
        self.relabel_local_attachments(textarea);
    }
}
