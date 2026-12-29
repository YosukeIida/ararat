#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_RECORD_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_RECORD_H_

#include <cstdint>
#include <initializer_list>
#include <memory>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "base/memory/scoped_refptr.h"
#include "base/memory/weak_ptr.h"
#include "base/time/time.h"

class GURL;
namespace base {
class FilePath;
class SequencedTaskRunner;
}  // namespace base

namespace ararat {

std::vector<std::string> DescribeProtectedMediaPlaylist(const GURL& data_url);

class ProtectedMediaRecord {
 public:
  using Values =
      std::initializer_list<std::pair<std::string_view, int64_t>>;

  static void Start(const base::FilePath& file, std::string_view engine);
  static void Stop();
  static ProtectedMediaRecord* Get();

  explicit ProtectedMediaRecord(const base::FilePath& file);
  ~ProtectedMediaRecord();

  void Add(std::string_view event, Values values = {});
  void AddPlaylist(const GURL& data_url);
  void AddEnd(std::string_view why, bool waits_for_key);
  void Fail(std::string_view why);
  bool TakeSession();
  bool failed() const { return failed_; }

 private:
  void Write(std::string_view line);

  const std::string file_;
  const scoped_refptr<base::SequencedTaskRunner> writer_;
  const base::TimeTicks started_ = base::TimeTicks::Now();
  int lines_ = 0;
  int sessions_ = 0;
  bool failed_ = false;
  base::WeakPtrFactory<ProtectedMediaRecord> weak_factory_{this};
};

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_RECORD_H_
