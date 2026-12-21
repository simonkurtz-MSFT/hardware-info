# Keep a PR branch up to date with `main`

The [sync workflow](../.github/workflows/sync-main.yml) lets maintainers opt a
PR into automatic merges from `main` so the author need not update the remote
branch after every push. It preserves branch history: it never rebases,
force-pushes, merges the PR into `main`, or updates a local checkout.

## Opt in

1. Once the workflow is on `main`, create a repository label named `sync-main`
   under **Issues > Labels > New label** if it does not already exist.
2. Apply it to an open PR targeting `main` whose head branch is in this
   repository. Drafts qualify; forks do not.
3. On the next push to `main`, check **Actions > Sync main into opted-in PRs**
   for the PR number and outcome. GitHub processes accepted updates
   asynchronously; check the PR's commits to confirm the merge.

Adding the label does not trigger a run. Leave it on for future pushes or remove it to opt out. Removal cannot cancel an update already requested.

## Skips and CI

The job checks whether the branch is behind, then rechecks eligibility, the head
and mergeability before requesting an update. GitHub guards the write against a
changed head SHA, not concurrent label or base changes. Up-to-date branches and
changed heads are skipped. Resolve conflicts manually; the next push to `main`
checks eligible PRs again. Unexpected API errors fail the job without
preventing attempts on other PRs.

The job checks out only its script from the push to `main`, never PR code. It
uses the built-in `GITHUB_TOKEN` with job-scoped `contents: write` and
`pull-requests: write` for GitHub's
[branch update API](https://docs.github.com/en/rest/pulls/pulls#update-a-pull-request-branch).
No extra secret is needed. Repository rules still apply.

After an update, matching `pull_request` workflows triggered by `synchronize`
**require approval**. A contributor with write access should review the new
head and select **Approve workflows to run** in the PR merge box. The token's
push does not trigger `push` workflows. See
[when `GITHUB_TOKEN` triggers workflow runs](https://docs.github.com/en/actions/concepts/security/github_token#when-github_token-triggers-workflow-runs).

To exercise the sync logic offline, use the supported Node.js LTS toolchain in
the [contributor instructions](../README.md#develop) and run
`node --test tests/automation/sync-main.test.cjs`. The tests use mock API
responses and do not update any branches.
