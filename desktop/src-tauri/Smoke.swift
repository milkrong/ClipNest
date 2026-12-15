import WebKit

// Compiled only by the optional smoke feature. Capture our own WKWebView, never the desktop.
@_cdecl("cn_verify") @MainActor func verify(_ raw: UnsafeRawPointer) {
  let web = Unmanaged<WKWebView>.fromOpaque(raw).takeUnretainedValue()
  Task { @MainActor in
    do {
      let helper = """
        const get = selector => document.querySelector(selector)
        const wait = async fn => {for(let i=0;i<300;i++){ if(fn()) return; await new Promise(r=>setTimeout(r,100)) } throw Error(String(fn)) }
        const click = async selector => {await wait(()=>get(selector));get(selector).click()}
        """
      _ = try await web.callAsyncJavaScript(
        helper + """

          await wait(()=>get('.demo') && /pine/i.test(get('.ocr p')?.textContent) && get('.canvas img')?.naturalWidth>300)
          if (document.querySelectorAll('.row').length!==5 || document.body.scrollWidth>window.innerWidth) throw Error("invalid layout")
          """, arguments: [:], in: nil, contentWorld: .page)
      let picture = try await web.takeSnapshot(configuration: nil)
      let png = NSBitmapImageRep(data: picture.tiffRepresentation!)!.representation(
        using: .png, properties: [:])!
      try png.write(
        to: URL(fileURLWithPath: FileManager.default.currentDirectoryPath).appendingPathComponent(
          "Desktop.png"))
      _ = try await web.callAsyncJavaScript(
        helper + """

          const main = get('main')
          const fits = selector => {
            const el = get(selector)
            if (!el || el.scrollWidth > el.clientWidth + 1 ||
                el.getBoundingClientRect().bottom > main.getBoundingClientRect().bottom + 1)
              throw Error("Layout overflow " + selector)
          }
          if (get('.list').scrollHeight > get('.list').clientHeight + 1) throw Error("Five rows should fit")
          main.style.width = '460px'
          main.style.height = '300px'
          for (const sel of ['header','nav','.row','.preview','footer']) fits(sel)
          if (get('.canvas').clientHeight < 50 || !get('.extract')) throw Error("Image preview too small")
          const input = get('.search input')
          const setQuery = value => {
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(input,value)
            input.dispatchEvent(new Event('input',{bubbles:true}))
          }
          setQuery("no-match-9834")
          await wait(()=>get('.empty') && !get('.row'))
          fits('.empty')
          await click('.empty button')
          await wait(()=>get('.row') && !input.value)
          setQuery('PINE')
          await wait(()=>document.querySelectorAll('.row').length===1)
          await click('.search button')
          await wait(()=>document.querySelectorAll('.row').length===5)
          input.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true}))
          await wait(()=>get('pre')?.textContent.includes('封面'))
          if (get('.extract') || !get('footer .primary')) throw Error("Invalid text actions")
          await click('.quiet')
          await wait(()=>!get('footer .on'))
          await click('button[title="设置"]')
          await click('.settings label:nth-of-type(2) input')
          await wait(()=>get('.settings label:nth-of-type(2) input').checked)
          fits('.settings')
          await click('.settings .danger')
          await click('.empty .danger')
          await wait(()=>get('.blank .primary') && !get('.row'))
          fits('.blank .empty')
          await click('.blank .primary')
          await wait(()=>get('footer .on') && !get('.blank .primary'))
          """, arguments: [:], in: nil, contentWorld: .page)
      print("PASS: WebView ↔ Rust, compact layout, OCR, filter, navigation, pause, settings, clear, resume")
      exit(0)
    } catch {
      print("FAIL: \(error)")
      exit(1)
    }
  }
}
