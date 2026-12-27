from pathlib import Path
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
main = (root / "ararat_main.mm").read_text()
deletion = (root / "ararat_profile_deletion.mm").read_text()
assert "ImprovedStartupBestEffortDelay" not in main, "Ordinary launches must keep Chromium's startup delay"
assert "AraratScheduleStartupCompletionForPendingDeletion();" in main.split("void PreMainMessageLoopRun() override {")[1].split("}")[0]
assert "resume_deletion = pending != nil;" in deletion
finish = deletion.split("- (void)finishUnregistered {")[1].split("- (void)advance {")[0]
assert "if (disk == Disk::kDirectory)" in finish, "A new deletion must wait until the directory is gone"
commit = deletion.split("if (!begin_())")[1].split("closing_ = YES;")[0]
assert "if (!committed_) ScheduleStartupCompletionForDeletion();" in commit
start = deletion.index("void ScheduleStartupCompletionForDeletion() {")
end = deletion.index("\n}", start) + 2
probe = """
#include <cassert>
#define FROM_HERE 0
bool resume_deletion, restoring, complete;
void (*scheduled)();
namespace base {
int Seconds(int n) { return n; }
auto BindOnce(void (*task)()) { return task; }
struct Runner {
  static Runner* GetCurrentDefault() { static Runner r; return &r; }
  void PostNonNestableDelayedTask(int, void (*task)(), int delay) {
    assert(delay == 1);
    scheduled = task;
  }
};
using SequencedTaskRunner = Runner;
}
namespace SessionRestore {
bool IsAnySessionCurrentlyRestoring() { return restoring; }
}
namespace AfterStartupTaskUtils {
bool IsBrowserStartupComplete() { return complete; }
void SetBrowserStartupIsCompleteForTesting() { assert(!complete); complete = true; }
}
""" + deletion[start:end] + deletion.split("}  // namespace")[1].split("bool AraratProfileDeletionCommitted")[0] + """
int main() {
  AraratScheduleStartupCompletionForPendingDeletion();
  assert(!scheduled && !complete);
  resume_deletion = restoring = true;
  AraratScheduleStartupCompletionForPendingDeletion();
  assert(scheduled && !complete);
  auto tick = scheduled;
  scheduled = nullptr;
  tick();
  assert(!complete && scheduled);
  restoring = false;
  scheduled();
  assert(complete);
  tick();
  complete = false;
  resume_deletion = false;
  scheduled = nullptr;
  ScheduleStartupCompletionForDeletion();
  assert(scheduled);
  scheduled();
  assert(complete);
}
"""
with tempfile.TemporaryDirectory() as directory:
    binary = Path(directory) / "startup"
    subprocess.run(["xcrun", "clang++", "-std=c++20", "-x", "c++", "-", "-o", binary], input=probe, text=True, check=True)
    subprocess.run([binary], check=True)
