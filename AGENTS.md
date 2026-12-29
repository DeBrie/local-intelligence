# Repository instructions for coding agents

Follow [CONTRIBUTING.md](CONTRIBUTING.md) for all repository changes. Coding agents are held to the same standards as human contributors.

## Before changing code or documentation

- When asked to implement, fix, test, document or maintain something, search existing open and closed GitHub issues and open PRs. Reuse the issue covering the work, or create one with the problem, requested outcome and acceptance criteria before starting implementation. Avoid duplicate or overlapping work. This includes small changes.
- Read-only questions and investigation do not need a new issue until a repository change is requested. Do not publish secrets, private details or vulnerability exploit information; use an appropriate private reporting channel for security concerns.
- If GitHub access is missing or issue creation is not permitted, report the blocker and obtain a valid issue reference before making repository changes. Never fabricate an issue number or claim a write succeeded without verification.
- Use a dedicated branch or fork, preferably with the issue number in its name. Preserve unrelated work. Do not push directly to `main`. Update existing labels, assignments or project statuses only if appropriate and authorised.

## Pull requests

- Open a PR against `main` and identify the linked GitHub issue in the body. Use `Closes #123` or `Fixes #123` only when the full issue is resolved; use `Part of #123` for partial work and state what remains. Do not use closing keywords for work that is not complete.
- Open as draft while work is unfinished, important validation is outstanding or the change is not yet reviewable. Mark ready for review only once its stated scope is complete, self-reviewed and appropriately tested. A finished partial PR may be ready while its issue remains open.
- Follow existing code patterns and Conventional Commits. Add or update tests and docs as needed. Use relevant repository checks and report actual results and any unrun checks. Never claim tests passed that were not run.
- Use the PR template. Keep the issue link and PR readiness accurate as scope changes. Preserve truthful contributor authorship and credit; do not attribute work to someone who did not perform it.
- Do not close an issue simply because a PR was raised. Closing keywords handle closure on merge into the default branch. Do not approve, merge, release or deploy without maintainer authorisation. Share the verified issue and PR links and review status with the requester.
