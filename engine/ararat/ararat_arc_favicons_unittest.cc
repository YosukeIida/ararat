#include "ararat/core/ararat_arc_favicons.h"

#include "base/files/scoped_temp_dir.h"
#include "sql/database.h"
#include "sql/test/test_helpers.h"
#include "testing/gtest/include/gtest/gtest.h"

namespace ararat {
namespace {

class ArcFaviconsTest : public testing::Test {
 protected:
  void SetUp() override {
    ASSERT_TRUE(temp_.CreateUniqueTempDir());
    path_ = temp_.GetPath().AppendASCII("Favicons");
  }

  base::FilePath path_;
  base::ScopedTempDir temp_;
};

TEST_F(ArcFaviconsTest, GroupsPagesAndChoosesTheWidestEligibleBitmap) {
  {
    sql::Database db(sql::test::kTestTag);
    ASSERT_TRUE(db.Open(path_));
    ASSERT_TRUE(db.Execute("CREATE TABLE favicons(id INTEGER PRIMARY KEY, url, icon_type)"));
    ASSERT_TRUE(db.Execute("CREATE TABLE icon_mapping(page_url, icon_id)"));
    ASSERT_TRUE(db.Execute("CREATE TABLE favicon_bitmaps(id INTEGER PRIMARY KEY, icon_id, width, height, image_data)"));
    ASSERT_TRUE(db.Execute(
        "INSERT INTO favicons VALUES(1,'https://wide.test/icon.png',1),"
        "(2,'https://small.test/icon.png',1),(3,'https://excluded.test/icon.png',1)"));
    ASSERT_TRUE(db.Execute(
        "INSERT INTO icon_mapping VALUES('https://wide.test/a',1),"
        "('https://wide.test/b',1),('https://wide.test/a',1),('invalid',1),"
        "('https://small.test/',2),('https://excluded.test/',3)"));
    ASSERT_TRUE(db.Execute(
        "INSERT INTO favicon_bitmaps VALUES(1,1,15,15,X'15'),"
        "(2,1,16,16,X'16'),(3,1,256,128,X'26'),(4,1,257,257,X'27'),"
        "(5,2,16,16,X'16'),(6,3,15,15,X'15'),(7,3,257,257,X'27')"));
  }

  auto icons = ReadArcFavicons(path_);
  ASSERT_TRUE(icons);
  ASSERT_EQ(icons->size(), 2u);
  const auto& wide = icons->front().favicon_url.host() == "wide.test"
                         ? icons->front()
                         : icons->back();
  const auto& small = &wide == &icons->front() ? icons->back() : icons->front();
  EXPECT_EQ(wide.favicon_url, GURL("https://wide.test/icon.png"));
  EXPECT_EQ(wide.png_data, std::vector<unsigned char>({0x26}));
  EXPECT_EQ(wide.urls, std::set<GURL>({GURL("https://wide.test/a"),
                                      GURL("https://wide.test/b")}));
  EXPECT_EQ(small.favicon_url, GURL("https://small.test/icon.png"));
  EXPECT_EQ(small.png_data, std::vector<unsigned char>({0x16}));
  EXPECT_EQ(small.urls, std::set<GURL>({GURL("https://small.test/")}));
}

TEST_F(ArcFaviconsTest, RejectsAnUnrecognizedDatabase) {
  {
    sql::Database db(sql::test::kTestTag);
    ASSERT_TRUE(db.Open(path_));
    ASSERT_TRUE(db.Execute("CREATE TABLE unknown_schema(id INTEGER)"));
  }
  EXPECT_FALSE(ReadArcFavicons(path_));
}

TEST_F(ArcFaviconsTest, ReadsLockedDatabaseButRejectsACorruptCopy) {
  {
    sql::Database db(sql::test::kTestTag);
    ASSERT_TRUE(db.Open(path_));
    ASSERT_TRUE(db.Execute("CREATE TABLE favicons(id INTEGER PRIMARY KEY, url, icon_type)"));
    ASSERT_TRUE(db.Execute("CREATE TABLE icon_mapping(page_url, icon_id)"));
    ASSERT_TRUE(db.Execute("CREATE TABLE favicon_bitmaps(id INTEGER PRIMARY KEY, icon_id, width, height, image_data)"));
    ASSERT_TRUE(db.Execute("CREATE TABLE unused(value); CREATE INDEX by_value ON unused(value)"));
    ASSERT_TRUE(db.Execute("BEGIN EXCLUSIVE"));
    EXPECT_TRUE(ReadArcFavicons(path_));
    ASSERT_TRUE(db.Execute("ROLLBACK"));
  }
  ASSERT_TRUE(sql::test::CorruptIndexRootPage(path_, "by_value"));
  ASSERT_TRUE(ReadArcFavicons(path_));
  {
    sql::Database db(sql::test::kTestTag);
    ASSERT_TRUE(db.Open(path_));
    ASSERT_TRUE(db.Execute("BEGIN EXCLUSIVE"));
    EXPECT_FALSE(ReadArcFavicons(path_));
    ASSERT_TRUE(db.Execute("ROLLBACK"));
  }
}

}  // namespace
}  // namespace ararat
