# Non-interactive mode

For information about non-interactive mode, see [this documentation](https://developers.openai.com/codex/noninteractive).

Pass `--pdf FILE` to attach a local PDF to a prompt. Repeat the flag for multiple
documents.

```shell
codex exec --pdf first-report.pdf --pdf second-report.pdf "Compare the reports."
```
