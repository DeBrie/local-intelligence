# Contributing to @local-intelligence

Thank you for your interest in contributing! This document provides guidelines for contributing to the project.

## Issue-first contributions

Every repository change (including documentation, tests and maintenance) must have a GitHub issue before implementation begins. The same process applies to humans and coding agents.

1. Search [existing issues](https://github.com/DeBrie/local-intelligence/issues), including closed issues, and check open pull requests for overlapping work. Reuse the relevant issue rather than opening a duplicate.
2. If no issue covers the requested work, create one describing the problem or desired outcome, scope and acceptance criteria. For suspected security vulnerabilities, use a private reporting channel rather than publishing sensitive details.
3. Work on a separate branch or fork. Prefer a branch name that identifies the issue, e.g. `feat/123-device-capabilities`. Use existing issue labels, assignees or project statuses where appropriate and permitted; do not claim someone else's work.
4. Open a pull request targeting `main` with an explicit issue reference:
   - `Closes #123` (or `Fixes #123`) if the PR fully resolves that issue and meets its acceptance criteria. GitHub closes the issue when the PR merges into the default branch.
   - `Part of #123` if the PR makes progress but more work remains. Describe the remaining scope; leave the issue open.
5. Use a draft PR while implementation or verification is in progress, or if important checks or acceptance criteria are outstanding. Mark it ready for review when its stated scope is complete, self-reviewed and appropriately tested. A complete, independently reviewable partial PR may be ready for review while its linked issue remains open.
6. Do not close issues manually just because a PR has been opened or merge a PR on behalf of a maintainer without approval. Update the issue/PR when scope or readiness changes.

Read-only investigation and answering questions do not require a new issue unless they lead to a repository change. If issue creation or linking is unavailable, report the blocker to a maintainer rather than bypassing the process. Existing PRs opened before this policy may be linked by their authors or maintainers as appropriate.

## Getting Started

1. Fork the repository
2. Clone your fork: `git clone https://github.com/YOUR_USERNAME/local-intelligence.git`
3. Install dependencies: `npm install`
4. Identify your issue (or create it) and create a branch: `git checkout -b feat/123-your-feature`

## Development Setup

Install stable Rust and the [mobile targets](rust/mobile/README.md#building-from-source) for each platform you plan to build. The storage tests use Cargo to compile the local retrieval runner.

```bash
# Install dependencies
npm install

# iOS: Install pods
cd apps/playground/ios && pod install && cd ../../..

# Run the playground app
nx run playground:run-ios
# or
nx run playground:run-android
```

## Commit Convention

We use [Conventional Commits](https://www.conventionalcommits.org/). Format: `type(scope): description`

**Types:** `feat`, `fix`, `docs`, `style`, `refactor`, `test`, `chore`

Use the package name or a shared [commit scope](commitlint.config.js).

**Examples:**

```bash
git commit -m "feat(core): add device capability detection"
git commit -m "fix(sentiment): handle empty text input"
git commit -m "docs(workspace): update README"
```

## Pull Request Process

1. Ensure your code passes linting: `npm run lint`
2. Ensure tests pass: `npm run test`
3. Update documentation if needed
4. Fill out the PR template, including the issue reference, remaining scope (if any) and actual testing results; explicitly report checks you couldn't run
5. Set the PR to draft or ready for review as described above; request maintainer review only when ready

## Code Style

- Follow existing code patterns
- Use TypeScript for React Native APIs and Rust for shared native logic. Follow the [Rust testing guide](rust/README.md) for runtime changes.
- Keep core as the only required Local Intelligence peer. Run `node --test tools/features.test.cjs` to verify package boundaries.
- Add JSDoc comments for public APIs
- Keep native code (Swift/Kotlin) consistent with existing style

## Testing

- Add unit tests for new functionality
- Run benchmarks for ML-related changes: `npm run benchmark:*`
- Test on both iOS and Android before submitting

## Reporting Issues

- Use the issue templates provided
- Include device/OS information for bugs
- Provide minimal reproduction steps

## Questions?

Open a [Discussion](https://github.com/DeBrie/local-intelligence/discussions) for questions or ideas.
