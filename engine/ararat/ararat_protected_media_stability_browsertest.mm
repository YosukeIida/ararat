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

#include "ararat/core/ararat_protected_media_fake_page.h"
#include "ararat/core/ararat_protected_media_test_counts.h"
#include "base/base64.h"
#include "base/command_line.h"
#include "base/containers/span.h"
#include "base/files/file.h"
#include "base/files/file_util.h"
#include "base/process/process.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/threading/thread_restrictions.h"
#include "base/timer/elapsed_timer.h"
#include "base/timer/timer.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/render_process_host.h"
#include "content/public/browser/web_contents.h"
#include "content/public/test/browser_test.h"
#include "net/test/embedded_test_server/http_request.h"
#include "net/test/embedded_test_server/http_response.h"

namespace ararat::protected_media_test {
namespace {

int Setting(std::string_view name, int fallback) {
  const auto* command = base::CommandLine::ForCurrentProcess();
  if (!command->HasSwitch(name)) {
    return fallback;
  }
  int value = 0;
  return base::StringToInt(command->GetSwitchValueASCII(name), &value) ? value
                                                                       : 0;
}

class ProtectedMediaStabilityTest : public ProtectedMediaBlobTest {
 public:
  ProtectedMediaStabilityTest() { record_requests_ = false; }

  void TearDownOnMainThread() override {
    sampling_.Stop();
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
  }

  Counts Current() { return ReadCounts(tab()->GetPrimaryMainFrame()); }

  void StartTrack(const std::string& playlist) {
    StartBlob(playlist, base::StrCat({kSource, R"(
      element.blob = url;
      element.addEventListener('pause', () => element.seen.push('pause'));
    )"}));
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

  void StartSampling(std::string_view name) {
    const auto web = WebKitProcesses();
    const auto gpu = WebKitProcesses("com.apple.WebKit.GPU.");
    ASSERT_EQ(web.size(), 1u);
    ASSERT_EQ(gpu.size(), 1u);
    const int browser_pid = base::GetCurrentProcId();
    pids_ = {browser_pid,
             tab()->GetPrimaryMainFrame()->GetProcess()->GetProcess().Pid(),
             web.front(), gpu.front()};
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
    constexpr std::string_view header =
        "ms,skips,browser_bytes,renderer_bytes,webcontent_bytes,gpu_bytes,"
        "pages,cdms,sessions,pending,key_requests,key_timers,fetches,hosts,players\n";
    ASSERT_TRUE(csv_.WriteAtCurrentPosAndCheck(base::as_byte_span(header)));
    began_ = base::TimeTicks::Now();
    ASSERT_NO_FATAL_FAILURE(Sample());
    sampling_.Start(FROM_HERE, base::Seconds(1), this,
                    &ProtectedMediaStabilityTest::Sample);
  }

  void Sample() {
    const auto elapsed = base::TimeTicks::Now() - began_;
    const Counts c = Current();
    std::string row =
        base::StrCat({base::NumberToString(elapsed.InMilliseconds()), ",",
                      base::NumberToString(skips_)});
    for (int pid : pids_) {
      rusage_info_v4 usage{};
      ASSERT_EQ(proc_pid_rusage(pid, RUSAGE_INFO_V4,
                                reinterpret_cast<rusage_info_t*>(&usage)),
                0);
      ASSERT_GT(usage.ri_phys_footprint, 0u);
      base::StrAppend(&row,
                      {",", base::NumberToString(usage.ri_phys_footprint)});
    }
    for (size_t count : {c.pages, c.cdms, c.sessions, c.pending, c.key_requests,
                         c.key_timers, c.fetches, c.hosts, c.players}) {
      base::StrAppend(&row, {",", base::NumberToString(count)});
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

 private:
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

IN_PROC_BROWSER_TEST_F(ProtectedMediaStabilityTest, MANUAL_RepeatedSkips) {
  const int skips = Setting("stability-skips", 5);
  ASSERT_GT(skips, 0);
  ASSERT_LE(skips, 1000);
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
        ASSERT_EQ(InPage("Number(!!(window.previous = video))"), 1);
      }
      const base::ElapsedTimer clock;
      StartTrack(Playlist(
          segments, phase == 3 ? "https://media.example/slow.mp4" : kMedia,
          phase == 4 ? kKey : ""));
      if (phase == 3) {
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
        if (!i) {
          ASSERT_NO_FATAL_FAILURE(StartSampling("skips"));
        }
        ASSERT_NO_FATAL_FAILURE(CheckDrained());
      }
      if (i) {
        ++skips_;
        EXPECT_EQ(InPage(R"((() => {
          const old = window.previous;
          delete window.previous;
          return Number(old !== video && old.paused && !old.hasAttribute('src'));
        })())"),
                  1);
        ASSERT_TRUE(content::ExecJs(tab(), R"(
          URL.revokeObjectURL(previous.blob);
          delete window.previous;
        )"));
        GTEST_LOG_(INFO) << "Skip " << i << " phase " << phase
                         << " ready after " << clock.Elapsed();
      }
      if (phase == 1 || phase == 2) {
        ASSERT_NO_FATAL_FAILURE(
            Seek(phase == 1 ? duration / 2 : duration - 1.5));
        EXPECT_TRUE(tab()->IsCurrentlyAudible());
      }
    }
  }
  const double before = PageTime();
  Pass(3.5);
  EXPECT_TRUE(Playing(before + 3));
  EXPECT_LE(Difference(), 1);
  EXPECT_NEAR(InPage("video.duration"), 4 * kSegmentSeconds, 0.1);
  EXPECT_EQ(Seen(), "");
  FinishPlayback();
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
    if (request.relative_url == "/media.mp4" &&
        request.headers.contains("Range")) {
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
