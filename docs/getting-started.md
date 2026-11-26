# Getting started with Codex CLI

For an overview of Codex CLI features, see [this documentation](https://developers.openai.com/codex/cli/features#running-in-interactive-mode).

Attach a local PDF to the initial prompt with `--pdf`. During an interactive
session, paste a local PDF path into the composer to attach it to the next prompt.

```shell
codex --pdf report.pdf "Summarize the report and flag open questions."
```

Repeat `--pdf` to attach multiple documents. The combined base64-encoded PDF
attachments are limited to 32 MiB per prompt.
