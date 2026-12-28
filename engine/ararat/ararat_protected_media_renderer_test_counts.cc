#include <memory>
#include <utility>

#include "ararat/core/ararat_protected_media_instances.h"
#include "ararat/core/ararat_protected_media_test.test-mojom.h"
#include "base/functional/bind.h"
#include "base/memory/raw_ref.h"
#include "base/task/single_thread_task_runner.h"
#include "content/public/renderer/render_frame.h"
#include "mojo/public/cpp/bindings/self_owned_associated_receiver.h"
#include "third_party/blink/public/common/associated_interfaces/associated_interface_registry.h"
#include "third_party/blink/public/platform/scheduler/web_agent_group_scheduler.h"
#include "third_party/blink/public/web/web_heap.h"
#include "third_party/blink/public/web/web_local_frame.h"
#include "v8/include/v8-cppgc.h"
#include "v8/include/v8.h"

namespace ararat::protected_media_test {
namespace {

class RendererProbe : public mojom::ProtectedMediaTest {
 public:
  explicit RendererProbe(v8::Isolate& isolate) : isolate_(isolate) {
    isolate_->AddGCEpilogueCallback(&OnMajorGC, this,
                                    v8::kGCTypeMarkSweepCompact);
  }

  ~RendererProbe() override {
    isolate_->RemoveGCEpilogueCallback(&OnMajorGC, this);
  }

  void CollectGarbage(CollectGarbageCallback done) override {
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostNonNestableTask(
        FROM_HERE, base::BindOnce(
                       [](CollectGarbageCallback done) {
                         blink::WebHeap::CollectAllGarbageForTesting();
                         std::move(done).Run();
                       },
                       std::move(done)));
  }

  void ReadCounts(ReadCountsCallback done) override {
    const auto& live = *g_media_instances_for_testing;
    v8::HeapStatistics heap;
    isolate_->GetHeapStatistics(&heap);
    const auto blink = isolate_->GetCppHeap()->CollectStatistics(
        cppgc::HeapStatistics::kBrief);
    std::move(done).Run(mojom::RendererCounts::New(
        live.readers.load(), live.factories.load(), live.demuxers.load(),
        live.renderers.load(), live.key_systems.load(),
        live.cdm_factories.load(), major_gcs_, heap.used_heap_size(),
        blink.used_size_bytes));
  }

 private:
  static void OnMajorGC(v8::Isolate*,
                        v8::GCType,
                        v8::GCCallbackFlags,
                        void* data) {
    ++static_cast<RendererProbe*>(data)->major_gcs_;
  }

  const raw_ref<v8::Isolate> isolate_;
  int major_gcs_ = 0;
};

void RegisterProbe(content::RenderFrame* frame) {
  frame->GetAssociatedInterfaceRegistry()
      ->AddInterface<mojom::ProtectedMediaTest>(base::BindRepeating(
          [](content::RenderFrame* frame,
             mojo::PendingAssociatedReceiver<mojom::ProtectedMediaTest>
                 receiver) {
            auto* scheduler = frame->GetWebFrame()->GetAgentGroupScheduler();
            mojo::MakeSelfOwnedAssociatedReceiver(
                std::make_unique<RendererProbe>(*scheduler->Isolate()),
                std::move(receiver));
          },
          base::Unretained(frame)));
}

ProtectedMediaInstances instances{.bind = &RegisterProbe};
const auto installed = g_media_instances_for_testing = &instances;

}
}
