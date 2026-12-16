/** 面板宿主通信。只接收父窗口的裁剪投影，并按内容实际高度调整独立面板。 */
function mountPanel(renderView, actionResult) {
  window.addEventListener('message', (event) => {
    if (event.source !== parent || !event.data) return
    const message = event.data
    if (message.type === 'view_sync' && message.view) {
      renderView(message.view, message.read_only !== false)
    } else if (message.type === 'action_result' && actionResult) {
      actionResult(message)
    }
  })

  const content = document.querySelector('main')
  const reportHeight = () => {
    parent.postMessage({ type: 'resize', height: Math.ceil(content.getBoundingClientRect().height) }, '*')
  }
  new ResizeObserver(reportHeight).observe(content)
  parent.postMessage({ type: 'ready' }, '*')
  reportHeight()
}
