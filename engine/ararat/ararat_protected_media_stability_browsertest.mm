#include "ararat/core/ararat_protected_media_webkit_test.h"

#include <libproc.h>
#include <sys/resource.h>

#include <algorithm>
#include <array>
#include <atomic>
#include <cmath>
#include <memory>
#include <string>
#include <string_view>
#include <vector>

#include "ararat/core/ararat_protected_media_fake_page.h"
#include "ararat/core/ararat_protected_media_test.test-mojom.h"
#include "ararat/core/ararat_protected_media_test_counts.h"
#include "base/base64.h"
#include "base/command_line.h"
#include "base/containers/span.h"
#include "base/files/file.h"
#include "base/files/file_util.h"
#include "base/process/process.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/test/test_future.h"
#include "base/threading/thread_restrictions.h"
#include "base/timer/elapsed_timer.h"
#include "base/timer/timer.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/render_process_host.h"
#include "content/public/browser/web_contents.h"
#include "content/public/test/browser_test.h"
#include "mojo/public/cpp/bindings/associated_remote.h"
#include "mojo/public/cpp/bindings/callback_helpers.h"
#include "net/http/http_byte_range.h"
#include "net/http/http_util.h"
#include "net/test/embedded_test_server/http_request.h"
#include "net/test/embedded_test_server/http_response.h"
#include "third_party/blink/public/common/associated_interfaces/associated_interface_provider.h"

namespace ararat::protected_media_test {
namespace {

int Setting(std::string_view name, int fallback) {
  const auto* command = base::CommandLine::ForCurrentProcess();
  if (!command->HasSwitch(name)) {
    return fallback;
  }
  int value = 0;
  return base::StringToInt(command->GetSwitchValueASCII(name), &value) ? value
                                                                       : -1;
}

class ProtectedMediaStabilityTest : public ProtectedMediaBlobTest {
 public:
  ProtectedMediaStabilityTest() { record_requests_ = false; }

  void TearDownOnMainThread() override {
    sampling_.Stop();
    probe_.reset();
    {
      base::ScopedAllowBlockingForTesting allow;
      csv_.Close();
    }
    ProtectedMediaBlobTest::TearDownOnMainThread();
  }

 protected:
  void RouteHosts(base::CommandLine* command_line) override {
    ProtectedMediaBlobTest::RouteHosts(command_line);
    command_line->AppendSwitch("no-proxy-server");
    const auto* test = ::testing::UnitTest::GetInstance()->current_test_info();
    const std::string_view name(test->name());
    if (name.ends_with("Skips") || name == "ReleasesReplacedTracks") {
      command_line->AppendSwitchASCII("js-flags", "--expose-gc");
      command_line->AppendSwitch("expose-internals-for-testing");
    }
  }

  Counts Current() { return ReadCounts(tab()->GetPrimaryMainFrame()); }

  std::string AttachTrack() {
    return base::StrCat({kSource, R"(
      element.blob = url;
      element.addEventListener('pause', () => element.seen.push('pause'));
    )"});
  }

  void StartTrack(const std::string& playlist) {
    StartBlob(playlist, AttachTrack());
  }

  bool Playing(double position) {
    return View() && wire_.moving && PageTime() >= position &&
           Time() >= position && tab()->IsCurrentlyAudible();
  }

  void Seek(double target) {
    ASSERT_TRUE(content::ExecJs(
        tab(), content::JsReplace("element.currentTime = $1", target)));
    ASSERT_TRUE(Wait(10, [&] {
      return View() && wire_.moving && std::abs(PageTime() - target) < 1 &&
             std::abs(Time() - target) < 1 &&
             Run("return !element.seeking").ExtractBool();
    }));
  }

  void CheckDrained() {
    const Counts expected{.pages = 1, .hosts = 1, .players = 1};
    ASSERT_TRUE(Wait(5, [&] { return Current() == expected; }));
    EXPECT_TRUE(HasNothingPending());
    EXPECT_EQ(InPage("Number(!endWait && !keysOfCdms.size && !sessions.size)"),
              1);
  }

  void StartSampling(std::string_view name, bool plain = false) {
    const int browser_pid = base::GetCurrentProcId();
    pids_[0] = browser_pid;
    pids_[1] = tab()->GetPrimaryMainFrame()->GetProcess()->GetProcess().Pid();
    ASSERT_GT(pids_[1], 0);
    if (!plain) {
      const auto web = WebKitProcesses();
      const auto gpu = WebKitProcesses("com.apple.WebKit.GPU.");
      ASSERT_EQ(web.size(), 1u);
      ASSERT_EQ(gpu.size(), 1u);
      pids_[2] = web.front();
      pids_[3] = gpu.front();
      ASSERT_GT(pids_[2], 0);
      ASSERT_GT(pids_[3], 0);
    }
    base::ScopedAllowBlockingForTesting allow;
    auto dir = base::CommandLine::ForCurrentProcess()->GetSwitchValuePath(
        "stability-csv-dir");
    if (dir.empty()) {
      ASSERT_TRUE(base::GetTempDir(&dir));
    }
    const auto file = dir.AppendASCII(
        base::StrCat({name, "-", base::NumberToString(browser_pid), ".csv"}));
    csv_ = base::File(file, base::File::FLAG_CREATE | base::File::FLAG_WRITE);
    ASSERT_TRUE(csv_.IsValid());
    GTEST_LOG_(INFO) << "Footprint CSV " << file.BaseName().value();
    std::string header =
        "ms,skips,browser_bytes,renderer_bytes,webcontent_bytes,gpu_bytes,"
        "pages,cdms,sessions,pending,key_requests,key_timers,fetches,hosts,"
        "players";
    if (probe_) {
      header += ",stage,major_gcs,v8_bytes,blink_bytes,readers,factories,"
                "demuxers,renderers,key_systems,cdm_factories,media_keys,"
                "media_sessions,old_start,old_middle,old_end,old_fetch,old_key,"
                "old_unpaused,old_loading,old_seeking";
    }
    header += '\n';
    ASSERT_TRUE(csv_.WriteAtCurrentPosAndCheck(base::as_byte_span(header)));
    began_ = base::TimeTicks::Now();
    ASSERT_NO_FATAL_FAILURE(Sample());
    sampling_.Start(FROM_HERE, base::Seconds(1), this,
                    &ProtectedMediaStabilityTest::Sample);
  }

  void Sample() { WriteSample("tick", nullptr); }

  void WriteSample(std::string_view stage, const mojom::RendererCounts* live) {
    const auto elapsed = base::TimeTicks::Now() - began_;
    const Counts c = Current();
    std::string row =
        base::StrCat({base::NumberToString(elapsed.InMilliseconds()), ",",
                      base::NumberToString(skips_)});
    ASSERT_EQ(pids_[1],
              tab()->GetPrimaryMainFrame()->GetProcess()->GetProcess().Pid());
    uint64_t renderer_bytes = 0;
    for (int pid : pids_) {
      if (!pid) {
        row += ",0";
        continue;
      }
      rusage_info_v4 usage{};
      ASSERT_EQ(proc_pid_rusage(pid, RUSAGE_INFO_V4,
                                reinterpret_cast<rusage_info_t*>(&usage)),
                0);
      ASSERT_GT(usage.ri_phys_footprint, 0u);
      if (pid == pids_[1])
        renderer_bytes = usage.ri_phys_footprint;
      base::StrAppend(&row,
                      {",", base::NumberToString(usage.ri_phys_footprint)});
    }
    for (size_t count : {c.pages, c.cdms, c.sessions, c.pending, c.key_requests,
                         c.key_timers, c.fetches, c.hosts, c.players}) {
      base::StrAppend(&row, {",", base::NumberToString(count)});
    }
    if (probe_) {
      base::StrAppend(&row, {",", stage});
      if (!live) {
        row.append(19, ',');
      } else {
        base::StrAppend(&row, {",", base::NumberToString(live->major_gcs), ",",
                               base::NumberToString(live->v8_bytes), ",",
                               base::NumberToString(live->blink_bytes)});
        for (int count :
             {live->readers, live->factories, live->demuxers, live->renderers,
              live->key_systems, live->cdm_factories}) {
          base::StrAppend(&row, {",", base::NumberToString(count)});
        }
        const auto result = Run(R"(
          const old = [0, 0, 0, 0, 0];
          let unpaused = 0, loading = 0, seeking = 0;
          window.retired = retired.filter(({ref, phase}) => {
            const audio = ref.deref();
            if (!audio) return false;
            ++old[phase];
            if (!audio.paused && !audio.ended) ++unpaused;
            if (audio.networkState === audio.NETWORK_LOADING) ++loading;
            if (audio.seeking) ++seeking;
            return true;
          });
          return [internals.mediaKeysCount(), internals.mediaKeySessionCount(),
                  ...old, unpaused, loading, seeking];
        )");
        ASSERT_TRUE(result.is_ok());
        ASSERT_EQ(result.ExtractList().size(), 10u);
        for (const auto& count : result.ExtractList()) {
          base::StrAppend(&row, {",", base::NumberToString(count.GetInt())});
          if (stage == "unloaded" || stage == "after_gc") {
            EXPECT_EQ(count.GetInt(), 0);
          }
        }
        if (stage == "after_gc")
          samples_.push_back({skips_, renderer_bytes / 1048576.0});
      }
    }
    row += '\n';
    base::ScopedAllowBlockingForTesting allow;
    ASSERT_TRUE(csv_.WriteAtCurrentPosAndCheck(base::as_byte_span(row)));
  }

  void FinishPlayback() {
    ASSERT_NO_FATAL_FAILURE(CheckDrained());
    sampling_.Stop();
    ASSERT_NO_FATAL_FAILURE(Sample());
    Open("about:blank");
    EXPECT_TRUE(Wait(5, [&] { return !View() && Current() == Counts{}; }));
  }

  int skips_ = 0;
  enum class SkipMode { kOriginal, kRelease, kPlain };
  void RepeatSkips(SkipMode mode);

  void BindProbe() {
    tab()->GetPrimaryMainFrame()->GetRemoteAssociatedInterfaces()->GetInterface(
        &probe_);
  }
  void CollectGarbage();
  mojom::RendererCountsPtr ReadRenderer();

 private:
  void Checkpoint(bool unloaded = false);
  void CheckSlope();
  struct SamplePoint {
    int skips;
    double mib;
  };
  std::vector<SamplePoint> samples_;
  mojo::AssociatedRemote<mojom::ProtectedMediaTest> probe_;
  mojom::RendererCountsPtr baseline_;
  bool release_ = false;
  std::array<int, 4> pids_{};
  base::File csv_;
  base::TimeTicks began_;
  base::RepeatingTimer sampling_;
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, MANUAL_ContinuousPlayback) {
  const int seconds = Setting("stability-seconds", 30);
  ASSERT_GE(seconds, 6);
  ASSERT_LE(seconds, 3600);
  StartTrack(Playlist(kMediaSegments));
  ASSERT_TRUE(Wait(15, [&] { return Playing(1); }));
  ASSERT_NO_FATAL_FAILURE(StartSampling("playback"));

  const int interval = std::min(60, seconds / 6);
  int stops = 0;
  int pauses = 0;
  double worst = 0;
  base::TimeDelta gap;
  base::TimeDelta including_controls;
  wire_.stops = 0;
  wire_.longest_silence = base::TimeDelta();
  const base::ElapsedTimer clock;
  for (int i = 0; i < seconds && !HasFatalFailure(); ++i) {
    @autoreleasepool {
      SCOPED_TRACE(i);
      if (i % interval == 0) {
        const int action = (i / interval) % 6;
        switch (action) {
          case 0:
            tab()->WasHidden();
            ASSERT_EQ(Run("return document.hidden"), true);
            break;
          case 1:
            ASSERT_NO_FATAL_FAILURE(Seek(PageTime() + 12));
            break;
          case 2:
            ASSERT_NO_FATAL_FAILURE(Seek(PageTime() - 12));
            break;
          case 3:
            ASSERT_NO_FATAL_FAILURE(
                Seek(PageTime() + ((i / interval) % 12 == 3 ? 240 : -240)));
            break;
          case 4: {
            ASSERT_TRUE(content::ExecJs(tab(), "element.pause()"));
            ASSERT_TRUE(Wait(5, [&] {
              return !wire_.moving && InPage("video.paused") == 1;
            }));
            const double paused = PageTime();
            Pass(0.5);
            EXPECT_EQ(PageTime(), paused);
            ASSERT_TRUE(content::ExecJs(tab(), "element.play()"));
            ASSERT_TRUE(Wait(5, [&] { return Playing(paused + 0.1); }));
            ++pauses;
            break;
          }
          case 5:
            tab()->WasShown();
            ASSERT_EQ(Run("return document.hidden"), false);
            break;
        }
        if (action >= 1 && action <= 4) {
          including_controls =
              std::max(including_controls, wire_.longest_silence);
          wire_.stops = 0;
          wire_.longest_silence = base::TimeDelta();
        }
      }
      const double before = PageTime();
      Pass(1);
      const double progress = PageTime() - before;
      worst = std::max(worst, Difference());
      const auto silence = std::max(wire_.longest_silence,
                                    base::TimeTicks::Now() - wire_.last_state);
      gap = std::max(gap, silence);
      stops = std::max(wire_.stops,
                       progress < 0.5 || !tab()->IsCurrentlyAudible() ? 1 : 0);
      if (stops || gap > base::Seconds(2) || worst > 1) {
        ADD_FAILURE() << "second " << i << " stops " << stops << " progress "
                      << progress << " s, max gap " << gap
                      << ", max difference " << worst << " s";
        break;
      }
    }
  }
  GTEST_LOG_(INFO) << "Playback " << clock.Elapsed() << " stops " << stops
                   << " max gap " << gap << " including controls "
                   << std::max(including_controls, gap) << " max difference "
                   << worst << " s";
  EXPECT_EQ(Run("return element.seen.filter(e => e === 'pause').length"),
            pauses);
  EXPECT_FALSE(wire_.reported.contains("paused"));
  EXPECT_FALSE(wire_.reported.contains("ended"));
  EXPECT_FALSE(wire_.reported.contains("error"));
  FinishPlayback();
}

mojom::RendererCountsPtr ProtectedMediaStabilityTest::ReadRenderer() {
  base::test::TestFuture<mojom::RendererCountsPtr> result;
  probe_->ReadCounts(mojo::WrapCallbackWithDefaultInvokeIfNotRun(
      result.GetCallback(), mojom::RendererCountsPtr()));
  return result.Take();
}

void ProtectedMediaStabilityTest::CollectGarbage() {
  base::test::TestFuture<void> done;
  probe_->CollectGarbage(
      mojo::WrapCallbackWithDefaultInvokeIfNotRun(done.GetCallback()));
  ASSERT_TRUE(done.Wait());
}

void ProtectedMediaStabilityTest::Checkpoint(bool unloaded) {
  Pass(0.2);
  auto before = ReadRenderer();
  ASSERT_TRUE(before);
  ASSERT_NO_FATAL_FAILURE(
      WriteSample(unloaded ? "stopped" : "before_gc", before.get()));
  ASSERT_EQ(Run("await gc({type: 'major', execution: 'async'}); return true"),
            true);
  auto major = ReadRenderer();
  ASSERT_TRUE(major);
  EXPECT_GT(major->major_gcs, before->major_gcs);
  ASSERT_NO_FATAL_FAILURE(
      WriteSample(unloaded ? "stopped_v8" : "after_v8", major.get()));
  ASSERT_NO_FATAL_FAILURE(CollectGarbage());
  Pass(0.2);
  auto after = ReadRenderer();
  ASSERT_TRUE(after);
  EXPECT_GT(after->major_gcs, major->major_gcs);
  ASSERT_NO_FATAL_FAILURE(
      WriteSample(unloaded ? "unloaded" : "after_gc", after.get()));
  EXPECT_LE(after->readers, baseline_->readers);
  EXPECT_LE(after->key_systems, baseline_->key_systems);
  EXPECT_LE(after->cdm_factories, baseline_->cdm_factories);
  EXPECT_EQ(after->factories, unloaded ? 0 : baseline_->factories);
  EXPECT_EQ(after->demuxers, unloaded ? 0 : baseline_->demuxers);
  EXPECT_EQ(after->renderers, unloaded ? 0 : baseline_->renderers);
}

void ProtectedMediaStabilityTest::CheckSlope() {
  double n = 0, x = 0, y = 0, xx = 0, xy = 0;
  for (const auto& [skip, mib] : samples_) {
    if (skip * 2 < skips_)
      continue;
    ++n;
    x += skip;
    y += mib;
    xx += skip * skip;
    xy += skip * mib;
  }
  if (n < 2) {
    GTEST_LOG_(INFO)
        << "No post-GC slope with one checkpoint in the second half";
    return;
  }
  const double slope = (n * xy - x * y) / (n * xx - x * x);
  GTEST_LOG_(INFO) << "Renderer after GC " << slope << " MiB/skip over " << n
                   << " checkpoints in the second half";
  if (release_ && skips_ >= 100) {
    EXPECT_GE(n, 5);
    EXPECT_LE(slope, 15.0 / std::max(250.0, skips_ / 2.0));
  }
}

void ProtectedMediaStabilityTest::RepeatSkips(SkipMode mode) {
  const bool plain = mode == SkipMode::kPlain;
  release_ = mode != SkipMode::kOriginal;
  const int skips = Setting("stability-skips", release_ ? 10 : 5);
  const int every = Setting("stability-gc-every", release_ ? 5 : 0);
  ASSERT_GT(skips, 0);
  ASSERT_LE(skips, 1000);
  ASSERT_GE(every, 0);
  ASSERT_EQ(every % 5, 0);
  if (every) {
    ASSERT_LE(every, 1000);
    if (release_ && skips >= 100)
      ASSERT_LE(every, skips / 10);
  }
  if (plain) {
    ASSERT_NO_FATAL_FAILURE(Open("https://other.example/player"));
    ASSERT_EQ(Run("return typeof WebKitMediaKeys"), "undefined");
  }
  ASSERT_EQ(Run("return typeof gc === 'function' && !!window.internals"), true);
  ASSERT_TRUE(content::ExecJs(tab(), R"(
    window.retired = [];
    window.unloadTrack = old => {
      old.pause();
      old.replaceChildren();
      old.removeAttribute('src');
      old.load();
      old.seen.length = 0;
      delete old.blob;
    };
  )"));
  BindProbe();
  for (int i = 0; i <= skips; ++i) {
    @autoreleasepool {
      if (HasFatalFailure()) {
        return;
      }
      SCOPED_TRACE(i);
      const int phase = i == skips ? 0 : i % 5;
      const int segments = i == skips ? 4 : 6 + i % 3;
      const double duration = segments * kSegmentSeconds;
      if (i) {
        ASSERT_TRUE(content::ExecJs(tab(), "window.previous = element"));
        if (!plain) {
          ASSERT_EQ(InPage("Number(!!(window.previous = video))"), 1);
        }
      }
      const base::ElapsedTimer clock;
      if (plain) {
        ASSERT_NO_FATAL_FAILURE(StartPlainBlob(segments, AttachTrack()));
      } else {
        ASSERT_NO_FATAL_FAILURE(StartTrack(Playlist(
            segments, phase == 3 ? "https://media.example/slow.mp4" : kMedia,
            phase == 4 ? kKey : "")));
      }
      if (plain) {
        if (phase < 3) {
          ASSERT_TRUE(WaitForTime(0.4));
        } else {
          ASSERT_TRUE(Wait(10, [&] {
            return Run("return element.readyState >= 1").ExtractBool();
          }));
        }
        EXPECT_EQ(Seen(), "");
        EXPECT_FALSE(View());
        EXPECT_EQ(Current(), Counts{});
      } else if (phase == 3) {
        ASSERT_TRUE(Wait(10, [&] {
          return Current().fetches > 0 &&
                 InPage("Number(video && video !== previous && !!endWait)") ==
                     1;
        }));
        EXPECT_LT(Run("return element.readyState").ExtractInt(), 3);
      } else if (phase == 4) {
        ASSERT_TRUE(Wait(10, [&] {
          return Current().key_requests > 0 && Seen().contains("webkitneedkey");
        }));
      } else {
        ASSERT_TRUE(Wait(15, [&] { return Playing(0.4); }));
        ASSERT_NEAR(InPage("video.duration"), duration, 0.1);
        ASSERT_NEAR(Run("return element.duration").ExtractDouble(), duration,
                    0.1);
        ASSERT_NO_FATAL_FAILURE(CheckDrained());
      }
      if (!i) {
        const std::string_view name = plain      ? "plain"
                                      : release_ ? "released"
                                                 : "skips";
        ASSERT_NO_FATAL_FAILURE(StartSampling(name, plain));
        baseline_ = ReadRenderer();
        ASSERT_TRUE(baseline_);
        EXPECT_EQ(baseline_->readers, plain ? 0 : 1);
        EXPECT_EQ(baseline_->factories, plain ? 0 : 1);
        EXPECT_EQ(baseline_->demuxers, plain ? 0 : 1);
        EXPECT_EQ(baseline_->renderers, plain ? 0 : 1);
        ASSERT_NO_FATAL_FAILURE(WriteSample("start", baseline_.get()));
      } else {
        ++skips_;
        if (!plain) {
          EXPECT_EQ(InPage(R"((() => {
            const old = window.previous;
            delete window.previous;
            return Number(old !== video && old.paused && !old.hasAttribute('src'));
          })())"),
                    1);
        }
        const auto retire = content::JsReplace(R"(
          retired.push({phase: $1, ref: new WeakRef(previous)});
          URL.revokeObjectURL(previous.blob);
          if ($2) unloadTrack(previous);
          delete window.previous;
        )",
                                               (i - 1) % 5, release_);
        ASSERT_TRUE(content::ExecJs(tab(), retire));
        GTEST_LOG_(INFO) << "Skip " << i << " phase " << phase
                         << " ready after " << clock.Elapsed();
      }
      if (phase == 1 || phase == 2) {
        const double target = phase == 1 ? duration / 2 : duration - 1.5;
        if (plain) {
          ASSERT_TRUE(content::ExecJs(
              tab(), content::JsReplace("element.currentTime = $1", target)));
          ASSERT_TRUE(Wait(10, [&] {
            return !Run("return element.seeking").ExtractBool() &&
                   std::abs(Time() - target) < 1;
          }));
        } else {
          ASSERT_NO_FATAL_FAILURE(Seek(target));
          EXPECT_TRUE(tab()->IsCurrentlyAudible());
        }
      }
      if (i && i < skips && every && i % every == 0) {
        ASSERT_NO_FATAL_FAILURE(Checkpoint());
      }
    }
  }
  const double before = plain ? Time() : PageTime();
  Pass(3.5);
  if (plain) {
    EXPECT_GE(Time(), before + 3);
  } else {
    EXPECT_TRUE(Playing(before + 3));
    EXPECT_LE(Difference(), 1);
    EXPECT_NEAR(InPage("video.duration"), 4 * kSegmentSeconds, 0.1);
    ASSERT_NO_FATAL_FAILURE(CheckDrained());
  }
  EXPECT_EQ(Seen(), "");
  sampling_.Stop();
  ASSERT_NO_FATAL_FAILURE(Checkpoint());
  CheckSlope();
  ASSERT_TRUE(content::ExecJs(tab(), R"(
    for (const {ref} of retired) {
      const old = ref.deref();
      if (old) unloadTrack(old);
    }
    URL.revokeObjectURL(element.blob);
    unloadTrack(element);
    retired.push({phase: 0, ref: new WeakRef(element)});
    delete window.element;
  )"));
  const Counts stopped = plain ? Counts{} : Counts{.pages = 1, .hosts = 1};
  EXPECT_TRUE(Wait(5, [&] { return Current() == stopped; }));
  ASSERT_NO_FATAL_FAILURE(Checkpoint(true));
  probe_.reset();
  Open("about:blank");
  EXPECT_TRUE(Wait(5, [&] { return !View() && Current() == Counts{}; }));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, ResumesReplacedTrack) {
  StartTrack(Playlist(6));
  ASSERT_TRUE(Wait(15, [&] { return Playing(0.4); }));
  ASSERT_NO_FATAL_FAILURE(Seek(12));
  ASSERT_TRUE(content::ExecJs(tab(), "window.firstTrack = element"));
  StartTrack(Playlist(3));
  ASSERT_TRUE(Wait(15, [&] { return Playing(0.4); }));
  ASSERT_EQ(Run("return firstTrack.seen.join()"), "pause");
  const double paused = Run("return firstTrack.currentTime").ExtractDouble();
  ASSERT_NEAR(paused, 12, 2);
  ASSERT_TRUE(content::ExecJs(tab(), R"(
    window.secondTrack = element;
    window.element = firstTrack;
    element.play();
  )"));
  ASSERT_TRUE(Wait(5, [&] { return Playing(paused + 0.5); }));
  EXPECT_NEAR(InPage("video.duration"), 6 * kSegmentSeconds, 0.1);
  EXPECT_LE(Difference(), 1);
  ASSERT_EQ(Run("return secondTrack.seen.join()"), "pause");

  ASSERT_TRUE(content::ExecJs(tab(), R"(
    window.element = secondTrack;
    element.currentTime = 6;
    element.play();
  )"));
  ASSERT_TRUE(Wait(5, [&] { return Playing(6.4); }));
  EXPECT_NEAR(Time(), 6.4, 1);
  EXPECT_LE(Difference(), 1);

  EXPECT_EQ(Run(R"(
    window.element = firstTrack;
    element.currentTime = 0;
    return element.currentTime;
  )"), 0);
  ASSERT_TRUE(content::ExecJs(tab(), "element.play()"));
  ASSERT_TRUE(Wait(5, [&] { return Playing(0.4); }));
  EXPECT_LT(Time(), 2);
  EXPECT_LT(PageTime(), 2);

  ASSERT_TRUE(Run("return secondTrack.paused && secondTrack.currentTime >= 6")
                  .ExtractBool());
  EXPECT_EQ(Run(R"(
    window.element = secondTrack;
    void element.play().catch(() => {});
    element.src = firstTrack.blob;
    element.load();
    return element.currentTime;
  )"), 0);
  ASSERT_TRUE(content::ExecJs(tab(), "element.play()"));
  ASSERT_TRUE(Wait(5, [&] { return Playing(0.4); }));
  EXPECT_NEAR(InPage("video.duration"), 6 * kSegmentSeconds, 0.1);
  EXPECT_LT(Time(), 2);
  EXPECT_LT(PageTime(), 2);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, ReleasesReplacedTracks) {
  ASSERT_TRUE(content::ExecJs(tab(), "window.retired = []"));
  for (int i = 0; i < 3; ++i) {
    StartTrack(Playlist(4));
    ASSERT_TRUE(Wait(15, [&] { return Playing(0.4); }));
    if (i < 2) {
      ASSERT_TRUE(content::ExecJs(tab(), R"(
        retired.push(new WeakRef(element));
        URL.revokeObjectURL(element.blob);
      )"));
    }
  }
  BindProbe();
  ASSERT_NO_FATAL_FAILURE(CollectGarbage());
  EXPECT_EQ(Run("return retired.filter(ref => ref.deref()).length"), 0);
  auto live = ReadRenderer();
  ASSERT_TRUE(live);
  EXPECT_EQ(live->factories, 1);
  EXPECT_EQ(live->demuxers, 1);
  EXPECT_EQ(live->renderers, 1);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, MANUAL_RepeatedSkips) {
  RepeatSkips(SkipMode::kOriginal);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, MANUAL_ReleasedSkips) {
  RepeatSkips(SkipMode::kRelease);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, MANUAL_PlainAudioSkips) {
  RepeatSkips(SkipMode::kPlain);
}

class ProtectedMediaRecoveryTest : public ProtectedMediaStabilityTest {
 protected:
  enum class Fault { kNone, kDelay, kFailure, kDisconnect, kCrash };

  void Recover(Fault fault) {
    constexpr double kUnread = (kMediaSegments - 10) * kSegmentSeconds;
    StartTrack(Playlist(kMediaSegments));
    ASSERT_TRUE(Wait(15, [&] { return Playing(1); }));
    ASSERT_NO_FATAL_FAILURE(CheckDrained());
    const base::ElapsedTimer incident;
    if (fault == Fault::kCrash) {
      ASSERT_NO_FATAL_FAILURE(KillWebKit());
    } else {
      next_ = fault;
      ASSERT_TRUE(content::ExecJs(tab(), content::JsReplace(
                                             "element.currentTime = $1", kUnread)));
      ASSERT_TRUE(Wait(5, [&] { return next_ == Fault::kNone; }));
    }
    if (fault == Fault::kDelay) {
      const bool resumed = Wait(15, [&] { return Playing(kUnread + 1); });
      GTEST_LOG_(INFO) << "Automatic recovery " << resumed << " after "
                       << incident.Elapsed();
      EXPECT_GE(incident.Elapsed(), base::Seconds(3));
      if (resumed) {
        EXPECT_LE(Difference(), 1);
        CheckDrained();
        return;
      }
      ADD_FAILURE() << "A delayed segment interrupted playback";
    }
    const bool error = WaitForError();
    GTEST_LOG_(INFO) << "Playback error " << error << " after "
                     << incident.Elapsed();
    EXPECT_TRUE(error);
    const base::ElapsedTimer retry;
    ASSERT_TRUE(content::ExecJs(tab(), R"(
      element.seen = [];
      element.load();
      void element.play().catch(() => {});
    )"));
    const bool resumed = Wait(15, [&] { return Playing(1); });
    GTEST_LOG_(INFO) << "Recovered on one reload " << resumed << " after "
                     << retry.Elapsed();
    ASSERT_TRUE(resumed);
    EXPECT_FALSE(Seen().contains("error"));
    EXPECT_LE(Difference(), 1);
    CheckDrained();
  }

 private:
  std::unique_ptr<net::test_server::HttpResponse> Respond(
      const net::test_server::HttpRequest& request) override {
    std::vector<net::HttpByteRange> wanted;
    std::vector<net::HttpByteRange> unread;
    const auto range = request.headers.find("Range");
    if (request.relative_url == "/media.mp4" && range != request.headers.end() &&
        net::HttpUtil::ParseRangeHeader(range->second, &wanted) &&
        net::HttpUtil::ParseRangeHeader(RangeOf(kMediaSegments - 12), &unread) &&
        wanted[0].first_byte_position() >= unread[0].first_byte_position()) {
      const Fault fault = next_.exchange(Fault::kNone);
      if (fault == Fault::kDelay) {
        auto slow = request;
        slow.relative_url = "/slow.mp4";
        return ProtectedMediaBlobTest::Respond(slow);
      }
      if (fault == Fault::kFailure) {
        auto response = std::make_unique<net::test_server::BasicHttpResponse>();
        response->set_code(net::HTTP_SERVICE_UNAVAILABLE);
        response->AddCustomHeader("Access-Control-Allow-Origin", "*");
        return response;
      }
      if (fault == Fault::kDisconnect) {
        return std::make_unique<net::test_server::RawHttpResponse>("", "");
      }
    }
    return ProtectedMediaBlobTest::Respond(request);
  }

  std::atomic<Fault> next_{Fault::kNone};
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecoveryTest, DelayedSegment) {
  Recover(Fault::kDelay);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecoveryTest, FailedSegment) {
  Recover(Fault::kFailure);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecoveryTest, ServerDisconnect) {
  Recover(Fault::kDisconnect);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecoveryTest, WebContentExit) {
  Recover(Fault::kCrash);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, MANUAL_KeyRotationCounts) {
  const int rotations = Setting("stability-rotations", 5);
  ASSERT_GT(rotations, 0);
  ASSERT_LE(rotations, 1000);
  FakeProtectedMediaPages pages;
  pages.Install();
  StartBlob(Playlist(3, kMedia, kKey), base::StrCat({kSource, R"(
    const keys = new WebKitMediaKeys('com.apple.fps.1_0');
    element.webkitSetMediaKeys(keys);
    element.onwebkitneedkey = event => {
      const session = keys.createSession('audio/mp4', event.initData);
      session.onwebkitkeymessage = () => session.update(new Uint8Array([1]));
      session.onwebkitkeyadded = () => {
        element.current?.close();
        element.current = session;
      };
    };
  )"}));
  const Counts active{
      .pages = 1, .cdms = 1, .sessions = 1, .hosts = 1, .players = 1};
  for (int i = 0; i <= rotations; ++i) {
    SCOPED_TRACE(i);
    if (i) {
      pages.Send(base::DictValue()
                     .Set("op", "needkey")
                     .Set("data", base::Base64Encode("skd://rotation-" +
                                                     base::NumberToString(i))));
    }
    ASSERT_TRUE(Wait(5, [&] {
      return pages.Count("update") == i + 1 && pages.Count("close") == i &&
             Current() == active &&
             Run("return !!element.current").ExtractBool();
    }));
  }
  ASSERT_TRUE(content::ExecJs(tab(), "element.current.close()"));
  const Counts closed{.pages = 1, .cdms = 1, .hosts = 1, .players = 1};
  EXPECT_TRUE(Wait(5, [&] { return Current() == closed; }));
  EXPECT_EQ(pages.Count("load"), 1);
  EXPECT_EQ(pages.created(), 1);
  EXPECT_EQ(pages.Count("close"), rotations + 1);
}

}
}
