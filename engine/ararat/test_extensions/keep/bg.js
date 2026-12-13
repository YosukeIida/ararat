chrome.runtime.onInstalled.addListener(() => {
  chrome.app.window.create("keep.html", {id: "keep"}, () => {
    if (chrome.runtime.lastError) console.error(chrome.runtime.lastError.message)
  })
})
