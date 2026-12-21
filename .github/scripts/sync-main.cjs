/**
 * Synchronize eligible same-repository pull request branches with main.
 *
 * Pull requests must have the sync-main label and target main. The script
 * rechecks mergeability and head SHA around GitHub's update operation to avoid
 * overwriting a changed branch. It only requests GitHub's branch update API.
 */
const { setTimeout: delay } = require('node:timers/promises');

function eligible(pr) {
  return pr.state === 'open' && pr.base.ref === 'main' && pr.head.ref !== 'main' &&
    pr.head.repo?.id === pr.base.repo.id && pr.labels.some(label => label.name === 'sync-main');
}

async function skipReason(pulls, params, head) {
  // GitHub computes mergeability asynchronously after the base or head changes.
  for (const wait of [0, 1000, 2000, 4000, 8000]) {
    if (wait) await delay(wait);
    const { data: pr } = await pulls.get(params);
    if (!eligible(pr)) return 'no longer eligible';
    if (pr.head.sha !== head.sha || pr.head.ref !== head.ref) return 'head changed';
    if (pr.mergeable === false) return 'merge conflict; resolve manually';
    if (pr.mergeable === true) return null;
  }
  throw new Error('GitHub could not determine mergeability; retry the run');
}

async function syncBranch(github, repo, pr) {
  const { pulls, repos } = github.rest;
  const params = { ...repo, pull_number: pr.number };
  if (!pr.head.sha) throw new Error('Missing PR head SHA');
  const { data: comparison } = await repos.compareCommitsWithBasehead({
    ...repo, basehead: `main...${pr.head.sha}`, per_page: 1,
  });
  if (!Number.isInteger(comparison.behind_by) || comparison.behind_by < 0) {
    throw new Error('Could not determine whether the branch is behind main');
  }
  if (comparison.behind_by === 0) return 'already up to date';

  const reason = await skipReason(pulls, params, pr.head);
  if (reason) return reason;
  try {
    await pulls.updateBranch({ ...params, expected_head_sha: pr.head.sha });
    return 'GitHub accepted the request to merge main into the PR branch';
  } catch (error) {
    // A 422 can also mean an unrelated validation failure. Only skip confirmed races.
    if (error.status === 409 || error.status === 422) {
      const changed = await skipReason(pulls, params, pr.head);
      if (changed) return changed;
    }
    throw error;
  }
}

module.exports = async function sync({ github, context, core }) {
  const prs = await github.paginate(github.rest.pulls.list, {
    ...context.repo, state: 'open', base: 'main', per_page: 100,
  }, page => page.data.filter(eligible));

  core.info(`Found ${prs.length} eligible PR(s).`);
  for (const pr of prs) {
    try {
      core.info(`PR #${pr.number}: ${await syncBranch(github, context.repo, pr)}`);
    } catch (error) {
      core.setFailed(`PR #${pr.number}: ${error.message}`);
    }
  }
};
