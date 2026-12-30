"""The hosted checks run once for each commit in the private repository, and always in the public one."""
import unittest
from pathlib import Path

WORKFLOW = Path(__file__).resolve().parent.parent / ".github" / "workflows" / "ci.yml"
RULE = "if: ${{ !(github.event.repository.private && github.event_name == 'push' && github.ref == 'refs/heads/main') }}"


class HostedChecks(unittest.TestCase):
    def test_only_the_private_main_is_left_out(self):
        lines = [line.strip() for line in WORKFLOW.read_text(encoding="utf-8").splitlines()]
        self.assertEqual([line for line in lines if line.startswith("if: ${{")], [RULE])
        for event in ("push:", "pull_request:", "workflow_dispatch:"):
            self.assertIn(event, lines)


if __name__ == "__main__":
    unittest.main()
