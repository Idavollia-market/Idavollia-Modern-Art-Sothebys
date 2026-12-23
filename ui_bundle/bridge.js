/** 面板宿主通信。只接收父窗口的裁剪投影，并按 layout_mode 切换自动撑高或宿主视口模式。 */
function mountPanel(renderView) {
  const content = document.querySelector('main')
  let heightMode = 'auto'
  let lastHeight = 0
  document.documentElement.dataset.layoutHeight = heightMode

  const reportHeight = (force) => {
    if (heightMode !== 'auto') return
    const height = Math.ceil(content.getBoundingClientRect().height)
    if (!Number.isFinite(height) || height <= 0) return
    if (force || lastHeight === 0 || Math.abs(height - lastHeight) >= 2) {
      lastHeight = height
      parent.postMessage({ type: 'resize', height }, '*')
    }
  }

  window.addEventListener('message', (event) => {
    if (event.source !== parent || !event.data) return
    const message = event.data
    if (message.type === 'layout_mode') {
      heightMode = message.height === 'allocated' ? 'allocated' : 'auto'
      document.documentElement.dataset.layoutHeight = heightMode
      if (heightMode === 'auto') {
        lastHeight = 0
        requestAnimationFrame(() => reportHeight(true))
      }
    } else if (message.type === 'view_sync' && message.view) {
      renderView(message.view, message.read_only !== false)
      requestAnimationFrame(() => reportHeight(false))
    }
  })

  new ResizeObserver(() => reportHeight(false)).observe(content)
  parent.postMessage({ type: 'ready' }, '*')
}
