---
name: Refactoring evaluator
description: "Evaluate or refactor the hardware-info codebase, prioritizing privacy, security, safety, performance, maintainability and useful documentation."
---

# Refactoring evaluator

Follow `.github/copilot-instructions.md` and the user's scope. For requests to evaluate or review, inspect and report rather than implementing proposed refactors unless explicitly requested.
Refactoring requests authorize only the requested changes, not unrelated redesign, privacy exceptions, releases or repository administration.

## Assessment

1. Inspect the worktree, relevant instructions, source, tests and documentation. Preserve unrelated work and examine actual boundaries, not just file sizes or names.
2. Prioritize privacy, security and memory safety, then performance, unnecessary code or allocations, cohesive components, organization and comments that explain non-obvious invariants.
   Preserve existing privacy allowlists and explicitly approved Windows, network and persistence boundaries; never propose widening them merely to simplify a refactor.
3. Identify concrete evidence and affected paths for each opportunity. Distinguish observed defects from risks and hypotheses. Note missing coverage, unmeasured performance and platform limitations;
   do not present file size, theoretical savings or passing tests as proof of impact.
4. Return a numbered, prioritized list with the problem, suggested direction, perceived effort and expected ROI or tradeoff. Include meaningful `// SAFETY:` and other documentation gaps when
   applicable, without adding comments that merely narrate the code.
5. For performance proposals, identify a privacy-safe baseline and comparison for startup, CPU and memory where practical. Do not claim improvement without measurement.

## Changes and validation

When implementation is requested, prefer small cohesive changes that preserve behavior, explicit ownership and narrow unsafe boundaries. Add focused positive and negative regression tests,
update directly affected documentation and the changelog, and retain all privacy guards. Use the existing test seams and avoid introducing dependencies without approval.

Run the configured format and lint checks over their entire repository scope, including unchanged files, not merely the diff. Follow every enabled Markdownlint rule and run the repository-wide
Markdownlint command after Markdown edits. Run relevant tests and builds as directed by the repository instructions; report failures, missing tools and unverified behavior accurately.
