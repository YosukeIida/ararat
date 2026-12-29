#include "ararat/core/ararat_history_files.h"
#include "ararat/core/ararat_history_sequence.h"

#include <string>
#include <utility>

#include "base/files/file_util.h"
#include "base/files/scoped_temp_dir.h"
#include "base/functional/bind.h"
#include "base/pickle.h"
#include "base/strings/string_number_conversions.h"
#include "base/test/task_environment.h"
#include "base/time/time.h"
#include "testing/gtest/include/gtest/gtest.h"

namespace ararat::tab_history {
namespace {
class HistoryFilesTest : public testing::Test {
 protected:
  void SetUp() override { ASSERT_TRUE(temp_.CreateUniqueTempDir()); }
  base::FilePath Path(const std::string& profile, const std::string& item) {
    return temp_.GetPath().AppendASCII(profile).AppendASCII("Ararat Tab History")
        .AppendASCII(base::HexEncode(item));
  }
  Restore History() {
    Restore result;
    result.selected = 0;
    result.url = "https://example.test/";
    sessions::SerializedNavigationEntry entry;
    entry.set_index(0);
    result.entries.push_back(std::move(entry));
    return result;
  }
  bool WriteFixture(const std::string& generation, const std::string& stored_item,
                    int selected, int count, bool entry, bool trailing) {
    base::Pickle pickle;
    pickle.WriteString(stored_item);
    pickle.WriteString("https://example.test/");
    pickle.WriteInt(selected);
    pickle.WriteInt(count);
    if (entry) for (int i = 0; i < count; ++i) History().entries[0].WriteToPickle(256 * 1024, &pickle);
    if (trailing) pickle.WriteInt(42);
    std::string bytes = "ARH1" + generation + std::string(8, '\0');
    bytes.append(pickle.AsStringView());
    return base::WriteFile(Path("Default", "item"), bytes);
  }
  base::ScopedTempDir temp_;
};

TEST_F(HistoryFilesTest, PersistsHistoryAndRejectsDifferentRowURL) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(files.Write("Default", "item", *generation, 8, History()));
  auto inspected = files.Inspect("Default", "item");
  EXPECT_TRUE(inspected.exists);
  EXPECT_TRUE(inspected.generation_current);
  EXPECT_EQ(inspected.admitted_at, 8u);
  EXPECT_EQ(inspected.count, 1);
  EXPECT_EQ(inspected.selected, 0);
  EXPECT_EQ(inspected.url, "https://example.test/");
  Files reopened(temp_.GetPath());
  auto history = reopened.Read("Default", "item", "https://example.test/");
  ASSERT_TRUE(history);
  EXPECT_EQ(history->selected, 0);
  EXPECT_EQ(history->entries.size(), 1u);
  EXPECT_FALSE(reopened.Read("Default", "item", "https://other.test/"));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
}

TEST_F(HistoryFilesTest, SessionStorageIsLocalToProfileAndItem) {
  Files files(temp_.GetPath());
  auto saved = History();
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 9, saved));
  ASSERT_TRUE(files.WriteCurrent("Default", "old", 1, History()));
  auto bad = saved;
  bad.storage_id = "not-an-id";
  ASSERT_TRUE(files.WriteCurrent("Default", "bad", 1, bad));
  SessionRows rows{{"tab", saved.url}, {"old", saved.url}, {"bad", saved.url}, {"copy", saved.url}};
  Files reopened(temp_.GetPath());
  EXPECT_EQ(StorageIds(), reopened.SessionIds("Profile 1", rows));
  EXPECT_EQ(StorageIds(), reopened.SessionIds("Default", {{"tab", "https://other.test/"}}));
  StorageIds expected{{{"tab", {saved.storage_id, 9}}}};
  EXPECT_EQ(expected, reopened.SessionIds("Default", rows));
  EXPECT_TRUE(reopened.Read("Default", "old", saved.url));
  EXPECT_TRUE(reopened.Read("Default", "bad", saved.url));
}

TEST_F(HistoryFilesTest, CorruptHistoryIsRejectedAndRemoved) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.Ensure("Default"));
  ASSERT_TRUE(base::WriteFile(Path("Default", "item"), "garbage"));
  EXPECT_EQ(base::unexpected(ReadError::Absent), files.Read("Default", "item", History().url));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
  ASSERT_TRUE(files.WriteCurrent("Default", "item", 1, History()));
  EXPECT_TRUE(files.Read("Default", "item", History().url));
}

TEST_F(HistoryFilesTest, TruncatedPickleIsRejectedAndRemoved) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(files.Write("Default", "item", *generation, 1, History()));
  std::string bytes;
  ASSERT_TRUE(base::ReadFileToString(Path("Default", "item"), &bytes));
  bytes.resize(48);
  ASSERT_TRUE(base::WriteFile(Path("Default", "item"), bytes));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
}

TEST_F(HistoryFilesTest, RejectsExcessiveCountAndInvalidSelection) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(WriteFixture(*generation, "item", 0, 14, true, false));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
  ASSERT_TRUE(WriteFixture(*generation, "item", 1, 1, true, false));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
}

TEST_F(HistoryFilesTest, RejectsTrailingDataAndWrongItem) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(WriteFixture(*generation, "item", 0, 1, true, true));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
  ASSERT_TRUE(WriteFixture(*generation, "other", 0, 1, true, false));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
}

TEST_F(HistoryFilesTest, RejectsOldGenerationDuringRead) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  auto old_generation = NewGeneration();
  ASSERT_NE(old_generation, *generation);
  ASSERT_TRUE(WriteFixture(old_generation, "item", 0, 1, true, false));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
}

TEST_F(HistoryFilesTest, PurgePreservesNewerAdmissionAndRemovesOlder) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(files.Write("Default", "item", *generation, 10, History()));
  EXPECT_TRUE(files.Purge("Default", "item", 10));
  EXPECT_TRUE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_TRUE(files.Purge("Default", "item", 11));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
  EXPECT_TRUE(files.Purge("Default", "item", 11));
}

TEST_F(HistoryFilesTest, PurgeSucceedsOnlyAfterUnreadableHistoryIsRemoved) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 1, History()));
  auto tab = Path("Default", "tab");
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0000));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab.DirName(), 0500));
  EXPECT_FALSE(files.Purge("Default", "tab", 2));
  EXPECT_TRUE(base::PathExists(tab));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab.DirName(), 0700));
  EXPECT_TRUE(files.Purge("Default", "tab", 2));
  EXPECT_FALSE(base::PathExists(tab));
}

TEST_F(HistoryFilesTest, PurgeDoesNotDependOnRemovingUnrelatedStrayFiles) {
  Files original(temp_.GetPath());
  auto generation = original.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(original.Write("Default", "item", *generation, 1, History()));
  auto stray = Path("Default", "item").DirName().AppendASCII("stray");
  ASSERT_TRUE(base::CreateDirectory(stray));
  ASSERT_TRUE(base::WriteFile(stray.AppendASCII("child"), "x"));
  ASSERT_TRUE(base::SetPosixFilePermissions(stray, 0500));
  Files reopened(temp_.GetPath());
  EXPECT_TRUE(reopened.Purge("Default", "item", 2));
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
  EXPECT_TRUE(base::SetPosixFilePermissions(stray, 0700));
}

TEST_F(HistoryFilesTest, UndeletableStrayAllowsSessionStorageSaveAndRestore) {
  auto stray = Path("Default", "tab").DirName().AppendASCII("stray");
  ASSERT_TRUE(base::CreateDirectory(stray));
  ASSERT_TRUE(base::WriteFile(stray.AppendASCII("child"), "x"));
  ASSERT_TRUE(base::SetPosixFilePermissions(stray, 0500));
  auto saved = History();
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  Files files(temp_.GetPath());
  EXPECT_TRUE(files.WriteCurrent("Default", "tab", 9, saved));
  Files reopened(temp_.GetPath());
  SessionRows rows{{"tab", saved.url}};
  StorageIds expected{{{"tab", {saved.storage_id, 9}}}};
  EXPECT_EQ(expected, reopened.SessionIds("Default", rows));
  EXPECT_TRUE(reopened.WriteCurrent("Default", "tab", 10, saved));
  EXPECT_TRUE(base::PathExists(stray.AppendASCII("child")));
  EXPECT_TRUE(base::SetPosixFilePermissions(stray, 0700));
}

TEST_F(HistoryFilesTest, IncompleteHistoryScanPreservesTheRestorableSession) {
  Files files(temp_.GetPath());
  auto saved = History();
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 9, saved));
  auto tab = Path("Default", "tab");
  auto dir = tab.DirName();
  ASSERT_TRUE(base::SetPosixFilePermissions(dir, 0000));
  Files reopened(temp_.GetPath());
  SessionRows rows{{"tab", saved.url}};
  EXPECT_EQ((StorageIds{{}, {"tab"}}), reopened.SessionIds("Default", rows));
  ASSERT_TRUE(base::SetPosixFilePermissions(dir, 0400));
  EXPECT_EQ((StorageIds{{}, {"tab"}}), reopened.SessionIds("Default", rows));
  ASSERT_TRUE(base::SetPosixFilePermissions(dir, 0500));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0000));
  EXPECT_EQ((StorageIds{{}, {"tab"}}), reopened.SessionIds("Default", rows));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0600));
  ASSERT_TRUE(base::SetPosixFilePermissions(dir, 0700));
  StorageIds expected{{{"tab", {saved.storage_id, 9}}}};
  EXPECT_EQ(expected, reopened.SessionIds("Default", rows));
}

TEST_F(HistoryFilesTest, UnreadableTabSurvivesScanAndReadUntilAccessReturns) {
  Files files(temp_.GetPath());
  auto saved = History();
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 9, saved));
  auto tab = Path("Default", "tab");
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0000));
  SessionRows rows{{"tab", saved.url}};
  EXPECT_EQ((StorageIds{{}, {"tab"}}), files.SessionIds("Default", rows));
  EXPECT_EQ(base::unexpected(ReadError::Unreadable), files.Read("Default", "tab", saved.url));
  Files reopened(temp_.GetPath());
  EXPECT_EQ((StorageIds{{}, {"tab"}}), reopened.SessionIds("Default", rows));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0600));
  StorageIds expected{{{"tab", {saved.storage_id, 9}}}};
  EXPECT_EQ(expected, reopened.SessionIds("Default", rows));
  EXPECT_TRUE(reopened.Read("Default", "tab", saved.url));
}

TEST_F(HistoryFilesTest, RestartRestoresNavigationAndStorageAfterReadFailure) {
  Files files(temp_.GetPath());
  auto saved = History();
  saved.entries.emplace_back();
  saved.entries.emplace_back();
  saved.selected = 1;
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 9, saved));
  auto tab = Path("Default", "tab");
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0000));
  EXPECT_EQ(base::unexpected(ReadError::Unreadable), files.Read("Default", "tab", saved.url));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0600));
  EXPECT_TRUE(files.Read("Default", "tab", saved.url));
  Files restarted(temp_.GetPath());
  auto restored = restarted.Read("Default", "tab", saved.url);
  ASSERT_TRUE(restored);
  EXPECT_EQ(3u, restored->entries.size());
  EXPECT_EQ(1, restored->selected);
  EXPECT_EQ(saved.storage_id, restored->storage_id);
}

TEST_F(HistoryFilesTest, ClearAfterUnreadableOpenDoesNotRestoreOldHistory) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 1, History()));
  ASSERT_TRUE(base::SetPosixFilePermissions(Path("Default", "tab"), 0000));
  EXPECT_EQ(base::unexpected(ReadError::Unreadable), files.Read("Default", "tab", History().url));
  ASSERT_TRUE(files.Clear("Default", NewGeneration()));
  Files reopened(temp_.GetPath());
  EXPECT_EQ(base::unexpected(ReadError::Absent), reopened.Read("Default", "tab", History().url));
}

TEST_F(HistoryFilesTest, UnreadableTabAllowsOtherTabsToSaveAndRestore) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 1, History()));
  ASSERT_TRUE(base::SetPosixFilePermissions(Path("Default", "tab"), 0000));
  Files writer(temp_.GetPath());
  auto saved = History();
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  ASSERT_TRUE(writer.WriteCurrent("Default", "other", 2, saved));
  Files reopened(temp_.GetPath());
  EXPECT_TRUE(reopened.Read("Default", "other", saved.url));
  StorageIds expected{{{"other", {saved.storage_id, 2}}}};
  EXPECT_EQ(expected, reopened.SessionIds("Default", {{"other", saved.url}}));
  expected.unreadable.insert("tab");
  EXPECT_EQ(expected, reopened.SessionIds("Default", {{"other", saved.url}, {"tab", saved.url}}));
  EXPECT_TRUE(base::PathExists(Path("Default", "tab")));
}

TEST_F(HistoryFilesTest, ExpiredUnreadableHistoryIsRemovedOnStartup) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 1, History()));
  auto tab = Path("Default", "tab");
  auto old = base::Time::Now() - base::Days(91);
  ASSERT_TRUE(base::TouchFile(tab, old, old));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab, 0000));
  Files reopened(temp_.GetPath());
  EXPECT_TRUE(reopened.Ensure("Default"));
  EXPECT_FALSE(base::PathExists(tab));
}

TEST_F(HistoryFilesTest, ExpiredHistoryIsNotRestoredWhenRemovalFails) {
  Files files(temp_.GetPath());
  auto saved = History();
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 9, saved));
  auto tab = Path("Default", "tab");
  auto old = base::Time::Now() - base::Days(91);
  ASSERT_TRUE(base::TouchFile(tab, old, old));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab.DirName(), 0500));
  Files reopened(temp_.GetPath());
  EXPECT_EQ(StorageIds(), reopened.SessionIds("Default", {{"tab", saved.url}}));
  EXPECT_FALSE(reopened.Read("Default", "tab", saved.url));
  EXPECT_TRUE(base::PathExists(tab));
  EXPECT_TRUE(base::SetPosixFilePermissions(tab.DirName(), 0700));
}

TEST_F(HistoryFilesTest, UnreadableMarkerPreservesTheRestorableSession) {
  Files files(temp_.GetPath());
  auto saved = History();
  saved.storage_id = "1c135d6b_f6cb_427c_8daa_0c0b4d510fb9";
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 9, saved));
  auto marker = temp_.GetPath().AppendASCII("Default").AppendASCII("Ararat Tab History Generation");
  ASSERT_TRUE(base::SetPosixFilePermissions(marker, 0000));
  Files reopened(temp_.GetPath());
  SessionRows rows{{"tab", saved.url}};
  EXPECT_EQ((StorageIds{{}, {"tab"}}), reopened.SessionIds("Default", rows));
  EXPECT_EQ(base::unexpected(ReadError::Unreadable), reopened.Read("Default", "tab", saved.url));
  EXPECT_EQ(base::unexpected(ReadError::Absent), reopened.Read("Default", "new", saved.url));
  EXPECT_FALSE(reopened.WriteCurrent("Default", "tab", 10, History()));
  ASSERT_TRUE(base::SetPosixFilePermissions(marker, 0600));
  StorageIds expected{{{"tab", {saved.storage_id, 9}}}};
  EXPECT_EQ(expected, reopened.SessionIds("Default", rows));
}

TEST_F(HistoryFilesTest, InvalidMarkerInvalidatesOldHistory) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(files.Write("Default", "item", *generation, 1, History()));
  auto marker = temp_.GetPath().AppendASCII("Default").AppendASCII("Ararat Tab History Generation");
  ASSERT_TRUE(base::WriteFile(marker, "invalid"));
  Files reopened(temp_.GetPath());
  auto replacement = reopened.Ensure("Default");
  ASSERT_TRUE(replacement);
  EXPECT_NE(*generation, *replacement);
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
}

TEST_F(HistoryFilesTest, MarkerWriteFailureRejectsProfile) {
  auto profile = temp_.GetPath().AppendASCII("Default");
  ASSERT_TRUE(base::CreateDirectory(profile.AppendASCII("Ararat Tab History Generation")));
  Files files(temp_.GetPath());
  EXPECT_EQ(std::nullopt, files.SessionIds("Default", {}));
  EXPECT_FALSE(files.Ensure("Default"));
  EXPECT_FALSE(files.Clear("Default", NewGeneration()));
  ASSERT_TRUE(base::DeleteFile(profile.AppendASCII("Ararat Tab History Generation")));
  EXPECT_FALSE(files.Ensure("Default"));
  auto generation = NewGeneration();
  EXPECT_TRUE(files.Clear("Default", generation));
  EXPECT_EQ(files.Ensure("Default"), generation);
}

TEST_F(HistoryFilesTest, OldGenerationIsRejectedUntilNextLaunchCanRemoveIt) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 1, History()));
  auto tab = Path("Default", "tab");
  ASSERT_TRUE(base::SetPosixFilePermissions(tab.DirName(), 0500));
  auto next = NewGeneration();
  EXPECT_FALSE(files.Clear("Default", next));
  Files reopened(temp_.GetPath());
  EXPECT_EQ(next, reopened.Ensure("Default"));
  EXPECT_FALSE(reopened.Read("Default", "tab", History().url));
  EXPECT_TRUE(base::PathExists(tab));
  ASSERT_TRUE(base::SetPosixFilePermissions(tab.DirName(), 0700));
  Files retry(temp_.GetPath());
  EXPECT_EQ(next, retry.Ensure("Default"));
  EXPECT_FALSE(base::PathExists(tab));
}

TEST_F(HistoryFilesTest, FailedGenerationChangeBlocksRestoreAcrossLaunches) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 1, History()));
  auto tab = Path("Default", "tab");
  auto dir = tab.DirName();
  ASSERT_TRUE(base::SetPosixFilePermissions(dir, 0500));
  ASSERT_TRUE(base::SetPosixFilePermissions(dir.DirName(), 0500));
  EXPECT_FALSE(files.Clear("Default", NewGeneration()));
  Files reopened(temp_.GetPath());
  EXPECT_FALSE(reopened.Read("Default", "tab", History().url));
  EXPECT_TRUE(base::PathExists(tab));
  ASSERT_TRUE(base::SetPosixFilePermissions(dir.DirName(), 0700));
  ASSERT_TRUE(base::SetPosixFilePermissions(dir, 0700));
  Files retry(temp_.GetPath());
  EXPECT_FALSE(retry.Read("Default", "tab", History().url));
  EXPECT_FALSE(base::PathExists(tab));
  ASSERT_TRUE(retry.WriteCurrent("Default", "tab", 2, History()));
  Files fresh(temp_.GetPath());
  EXPECT_TRUE(fresh.Read("Default", "tab", History().url));
}

TEST_F(HistoryFilesTest, ClearReportsFailureWhenNoDirectoryIsWritable) {
  Files files(temp_.GetPath());
  ASSERT_TRUE(files.WriteCurrent("Default", "tab", 1, History()));
  auto dir = Path("Default", "tab").DirName();
  ASSERT_TRUE(base::SetPosixFilePermissions(dir, 0500));
  ASSERT_TRUE(base::SetPosixFilePermissions(dir.DirName(), 0500));
  ASSERT_TRUE(base::SetPosixFilePermissions(temp_.GetPath(), 0500));
  EXPECT_FALSE(files.Clear("Default", NewGeneration()));
  EXPECT_FALSE(files.Read("Default", "tab", History().url));
  EXPECT_TRUE(base::SetPosixFilePermissions(temp_.GetPath(), 0700));
  EXPECT_TRUE(base::SetPosixFilePermissions(dir.DirName(), 0700));
  EXPECT_TRUE(base::SetPosixFilePermissions(dir, 0700));
}

TEST_F(HistoryFilesTest, FailedClearCanRetryTheSameGeneration) {
  Files files(temp_.GetPath());
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  ASSERT_TRUE(files.Write("Default", "item", *generation, 1, History()));
  auto stray = Path("Default", "item").DirName().AppendASCII("stray");
  ASSERT_TRUE(base::CreateDirectory(stray));
  ASSERT_TRUE(base::WriteFile(stray.AppendASCII("child"), "x"));
  ASSERT_TRUE(base::SetPosixFilePermissions(stray, 0500));
  auto next = NewGeneration();
  EXPECT_FALSE(files.Clear("Default", next));
  EXPECT_TRUE(base::SetPosixFilePermissions(stray, 0700));
  EXPECT_TRUE(files.Clear("Default", next));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_EQ(files.Ensure("Default"), next);
}

TEST_F(HistoryFilesTest, ProfilesAreIsolatedAndClearRejectsOldGeneration) {
  Files files(temp_.GetPath());
  auto first = files.Ensure("Default");
  auto second = files.Ensure("Profile 1");
  ASSERT_TRUE(first);
  ASSERT_TRUE(second);
  ASSERT_TRUE(files.Write("Default", "item", *first, 1, History()));
  ASSERT_TRUE(files.Write("Profile 1", "item", *second, 1, History()));
  const auto fresh = NewGeneration();
  ASSERT_TRUE(files.Clear("Default", fresh));
  EXPECT_FALSE(files.Write("Default", "item", *first, 1, History()));
  EXPECT_FALSE(files.Read("Default", "item", "https://example.test/"));
  EXPECT_TRUE(files.Read("Profile 1", "item", "https://example.test/"));
  EXPECT_TRUE(files.Write("Default", "item", fresh, 2, History()));
}

TEST_F(HistoryFilesTest, RejectsUnsafeProfileAndOversizedItem) {
  Files files(temp_.GetPath());
  EXPECT_FALSE(files.Ensure("../other"));
  EXPECT_FALSE(files.Ensure(std::string("Default\0other", 13)));
  auto generation = files.Ensure("Default");
  ASSERT_TRUE(generation);
  EXPECT_FALSE(files.Write("Default", std::string(101, 'a'), *generation, 1, History()));
  EXPECT_TRUE(files.Purge("Default", std::string(101, 'a'), 1));
}

TEST_F(HistoryFilesTest, SequenceOrdersWritesPurgesAndReads) {
  base::test::TaskEnvironment tasks;
  FileSequence files(temp_.GetPath());
  std::optional<std::string> generation;
  files.Ensure("Default", base::BindOnce([](std::optional<std::string>* out, std::optional<std::string> value) {
    *out = std::move(value);
  }, &generation));
  tasks.RunUntilIdle();
  ASSERT_TRUE(generation);
  bool written = false;
  bool purged = false;
  ReadResult result;
  files.Write("Default", "item", *generation, 2, History(),
      base::BindOnce([](bool* out, bool value) { *out = value; }, &written));
  files.Purge("Default", "item", 3,
      base::BindOnce([](bool* out, bool value) { *out = value; }, &purged));
  files.Read("Default", "item", "https://example.test/",
      base::BindOnce([](ReadResult* out, ReadResult value) { *out = std::move(value); }, &result));
  tasks.RunUntilIdle();
  EXPECT_TRUE(written);
  EXPECT_TRUE(purged);
  EXPECT_FALSE(result);
}

TEST_F(HistoryFilesTest, InitialWriteCompletesBeforeFollowingClear) {
  base::test::TaskEnvironment tasks;
  FileSequence files(temp_.GetPath());
  bool written = false;
  bool cleared = false;
  files.WriteCurrent("Default", "item", 2, History(),
      base::BindOnce([](bool* out, bool value) { *out = value; }, &written));
  files.Clear("Default", NewGeneration(),
      base::BindOnce([](bool* out, bool value) { *out = value; }, &cleared));
  tasks.RunUntilIdle();
  EXPECT_TRUE(written);
  EXPECT_TRUE(cleared);
  EXPECT_FALSE(base::PathExists(Path("Default", "item")));
}
}  // namespace
}  // namespace ararat::tab_history
