const assert = require('node:assert/strict');
const test = require('node:test');
const sync = require('../../.github/scripts/sync-main.cjs');

const repo = { owner: 'example', repo: 'project' };

function pr(number, fields = {}) {
  return {
    number, state: 'open', labels: [{ name: 'sync-main' }], mergeable: true,
    base: { ref: 'main', repo: { id: 1 } },
    head: { ref: `work/${number}`, sha: `${number}`.padStart(40, '0'), repo: { id: 1 } },
    ...fields,
  };
}

function fixture(...pages) {
  const current = new Map(pages.flat().map(p => [p.number, p]));
  const comparisons = [], updates = [], failures = [];
  const pulls = {
    list() {},
    get: ({ pull_number }) => ({ data: current.get(pull_number) }),
    updateBranch: params => updates.push(params),
  };
  const behind = new Map();
  const repos = {
    compareCommitsWithBasehead({ basehead }) {
      comparisons.push(basehead);
      return { data: { behind_by: behind.get(basehead) ?? 1 } };
    },
  };
  const github = {
    rest: { pulls, repos },
    paginate(list, params, select) {
      assert.equal(list, pulls.list);
      assert.equal(params.base, 'main');
      assert.equal(params.state, 'open');
      return pages.flatMap(data => select({ data }));
    },
  };
  const core = { info() {}, setFailed: message => failures.push(message) };
  return { current, comparisons, behind, pulls, updates, failures,
    run: () => sync({ github, context: { repo }, core }) };
}

test('only behind, labeled, same-repository PRs on main are updated across pages', async () => {
  const f = fixture([
    pr(1, { labels: [] }), pr(2, { head: { repo: { id: 2 } } }),
    pr(3, { head: { repo: null } }), pr(4, { state: 'closed' }),
    pr(5, { base: { ref: 'release' } }), pr(6, { head: { ref: 'main', repo: { id: 1 } } }),
  ], [pr(7), pr(8, { draft: true })]);
  f.behind.set(`main...${pr(7).head.sha}`, 0);
  await f.run();
  assert.deepEqual(f.comparisons, [`main...${pr(7).head.sha}`, `main...${pr(8).head.sha}`]);
  assert.deepEqual(f.updates, [{ ...repo, pull_number: 8, expected_head_sha: pr(8).head.sha }]);
  assert.deepEqual(f.failures, []);
});

test('rechecks eligibility, head and conflicts before updating', async () => {
  const f = fixture([pr(1), pr(2), pr(3), pr(4), pr(5)]);
  f.current.set(1, pr(1, { labels: [] }));
  f.current.set(2, pr(2, { state: 'closed' }));
  f.current.set(3, pr(3, { base: { ref: 'release' } }));
  f.current.set(4, pr(4, { head: { ...pr(4).head, sha: pr(6).head.sha } }));
  f.current.set(5, pr(5, { mergeable: false }));
  await f.run();
  assert.deepEqual(f.updates, []);
  assert.deepEqual(f.failures, []);
});

test('waits for pending mergeability and rechecks the label', async () => {
  const f = fixture([pr(1)]);
  const responses = [pr(1, { mergeable: null }), pr(1, { labels: [] })];
  f.pulls.get = () => ({ data: responses.shift() });
  await f.run();
  assert.equal(responses.length, 0);
  assert.deepEqual(f.updates, []);
  assert.deepEqual(f.failures, []);
});

test('skips confirmed races but reports unexpected failures and continues', async () => {
  const f = fixture([pr(1), pr(2), pr(3), pr(4), pr(5)]);
  f.pulls.updateBranch = ({ pull_number: n }) => {
    if (n === 1) f.current.set(n, pr(n, { head: { ...pr(n).head, sha: pr(6).head.sha } }));
    if (n === 2) f.current.set(n, pr(n, { mergeable: false }));
    if (n < 5) throw Object.assign(new Error('rejected'), { status: [422, 409, 422, 403][n - 1] });
    f.updates.push(n);
  };
  await f.run();
  assert.deepEqual(f.updates, [5]);
  assert.deepEqual(f.failures, ['PR #3: rejected', 'PR #4: rejected']);
});
