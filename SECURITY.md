# Security policy

## Reporting a vulnerability

Please **don't open a public issue** for security problems. Use GitHub's private
[security advisory form](https://github.com/12coolmuy/ModCheckpoint/security/advisories/new)
with steps to reproduce. You'll get a reply within 7 days.

## What we care about most

ModCheckpoint writes into game folders, so these are in scope and taken seriously:

- Writing or deleting anything **outside the folders a user selected** (path traversal, link following).
- A restore that **loses data** or reports success without having verified the result.
- Crafted `.mcpbackup` files or templates that cause files to be written outside tracked folders,
  or that get imported without integrity checks.
- Any network access. ModCheckpoint must work completely offline.

Design notes: relative paths from checkpoints and backups are validated (no `..`, no absolute paths,
no drive prefixes), every existing path component is checked so writes never pass through
symlinks or junctions, and backup objects are re-hashed before use.

## Verifying downloads

Releases include `SHA256SUMS.txt`, and binaries are built by the public GitHub Actions release
workflow. The installer is not code-signed yet.
