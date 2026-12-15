import WebKit

// Compiled only by the optional smoke feature. Capture our own WKWebView, never the desktop.
@_cdecl("cn_verify") @MainActor func verify(_ raw: UnsafeRawPointer) {
  let web = Unmanaged<WKWebView>.fromOpaque(raw).takeUnretainedValue()
  Task { @MainActor in
    do {
      let helper = """
        const get = selector => document.querySelector(selector)
        const wait = async (fn, attempts=150) => {for(let i=0;i<attempts;i++){ if(fn()) return; await new Promise(r=>setTimeout(r,100)) } throw Error(String(fn)+" | "+document.body.innerText.slice(0,500)+" | "+get(".canvas img")?.naturalWidth+" | "+location.href) }
        const click = async selector => {await wait(()=>get(selector));get(selector).click()}
        """
      _ = try await web.callAsyncJavaScript(
        helper + """

          await wait(()=>get('.demo') && /pine/i.test(get('.ocr p')?.textContent) && get('.canvas img')?.naturalWidth>300,1200)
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
          if(!get('#persist').disabled) {
            await click('#persist')
            await click('.storage .primary')
            await wait(()=>get('#persist')?.checked)
            await click('#mcp')
            await wait(()=>get('#mcp').checked)
            await click('#semantic')
            await wait(()=>get('#semantic').checked && get('.settings').textContent.includes("已就绪"))
            await click('header button')
            await click('.favorite')
            await wait(()=>get('.favorite')?.getAttribute('aria-pressed')==='true')
            await click('.share')
            await wait(()=>get('.grant pre')?.textContent.includes('封面'))
            await click('.grant .primary')
            await wait(()=>get('.share')?.getAttribute('aria-pressed')==='true')
            for (const sel of ['header','nav','.row','.preview','footer']) fits(sel)
            await click('.share')
            await wait(()=>get('.share')?.getAttribute('aria-pressed')==='false')
            const field=get('.search input')
            Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(field,'何时开会讨论颜色')
            field.dispatchEvent(new Event('input',{bubbles:true}))
            await wait(()=>get('pre')?.textContent.includes('配色方案'))
            await click('button[title="设置"]')
            await click('#mcp')
            await wait(()=>!get('#mcp').checked)
            await click('#persist')
            await click('.storage .danger')
            await wait(()=>get('#persist') && !get('#persist').checked)
          }
          await click('.settings .danger')
          await click('.empty .danger')
          await wait(()=>get('.blank .primary') && !get('.row'))
          fits('.blank .empty')
          await click('.blank .primary')
          await wait(()=>get('footer .on') && !get('.blank .primary'))
          """, arguments: [:], in: nil, contentWorld: .page)
      print("PASS: WebView ↔ Rust, compact layout, OCR, filter, navigation, pause, settings, clear, resume")
      if ProcessInfo.processInfo.environment["CLIPNEST_SMOKE_DIR"] != nil {
        print("PASS: save, favorite, explicit MCP consent, revocation, semantic retrieval, storage off")
      }
      let editor = helper + """

        const tool = name => click('button[title="'+name+'"]')
        const waitCanvas = async () => {
          await wait(()=>get('.stage canvas')?.width>100 && get('.stage canvas')?.height>40)
          await new Promise(r=>requestAnimationFrame(()=>requestAnimationFrame(r)))
        }
        const drag = async (x,y,a=x,b=y) => {
          await waitCanvas()
          const target=get('.stage canvas'), rect=target.getBoundingClientRect()
          for (const [type,u,v] of [['pointerdown',x,y],['pointermove',(x+a)/2,(y+b)/2],['pointerup',a,b]]) {
            target.dispatchEvent(new PointerEvent(type,{bubbles:true,button:0,pointerId:1,clientX:rect.left+u*rect.width,clientY:rect.top+v*rect.height}))
          }
          await new Promise(r=>setTimeout(r,50))
        }
        const dimensions = () => get('.options small')?.textContent
        const rows = () => document.querySelectorAll('.row').length
        """
      _ = try await web.callAsyncJavaScript(
        editor + """

          await click('.capture')
          await waitCanvas()
          if(dimensions()!=='1640 × 776') throw Error("wrong source "+dimensions())
          const main=get('.editor')
          main.style.width='460px'
          main.style.height='300px'
          await waitCanvas()
          for(const s of ['header','.options','footer']) {
            if(get(s).scrollWidth>get(s).clientWidth+1) throw Error('editor overflow '+s)
          }
          main.style.width=''
          main.style.height=''
          await waitCanvas()
          await tool("矩形")
          await drag(.045,.335,.70,.535)
          await tool("箭头")
          await drag(.81,.68,.72,.49)
          await tool("文字")
          await tool("大")
          await drag(.66,.705)
          const field=get('.options input')
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(field,'标题加粗')
          field.dispatchEvent(new Event('input',{bubbles:true}))
          await wait(()=>get('.options .apply:enabled'))
          field.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',isComposing:true,bubbles:true}))
          if(!get('.options input'))throw Error('IME interrupted')
          await click('.options .apply')
          await wait(()=>!get('.options input'))
          await waitCanvas()
          """, arguments: [:], in: nil, contentWorld: .page)
      let annotated = try await web.takeSnapshot(configuration: nil)
      let output = NSBitmapImageRep(data: annotated.tiffRepresentation!)!.representation(
        using: .png, properties: [:])!
      try output.write(to: URL(fileURLWithPath: FileManager.default.currentDirectoryPath)
          .appendingPathComponent("Editor.png"))
      _ = try await web.callAsyncJavaScript(
        editor + """

          await tool("画笔")
          await drag(.08,.58,.3,.60)
          await tool("椭圆")
          await drag(.05,.10,.47,.25)
          await tool("遮挡")
          await drag(.05,.71,.36,.84)
          await tool("放大")
          await tool("裁切")
          await drag(.95,.95,.025,.025)
          await wait(()=>get('.apply'))
          const cropped=dimensions()
          if(cropped==='1640 × 776')throw Error('missing crop')
          await click('.apply')
          await tool("撤销")
          await wait(()=>dimensions()==='1640 × 776')
          await tool("重做")
          await wait(()=>dimensions()===cropped)
          await click('footer .primary')
          await wait(()=>rows()===1 && get('.info')?.textContent===cropped)
          await click('.edit-image')
          await waitCanvas()
          if(dimensions()!==cropped)throw Error('reopened thumbnail')
          const c=get('.stage canvas'), ctx=c.getContext('2d')
          const pixel=ctx.getImageData(Math.floor(c.width*.17),Math.floor(c.height*.8),1,1).data
          if(pixel[0]!==23||pixel[1]!==25||pixel[2]!==28||pixel[3]!==255)throw Error('wrong cover '+pixel)
          const red = (x,y,w,h) => {
            const rgba=ctx.getImageData(x*c.width,y*c.height,w*c.width,h*c.height).data
            for(let i=0;i<rgba.length;i+=4) if(rgba[i]>200&&rgba[i+1]<100&&rgba[i+2]<120) return true
            return false
          }
          if(!red(.02,.32,.7,.05)||!red(.74,.5,.14,.21)||!red(.68,.73,.3,.16)||!red(.02,.08,.5,.2)||!red(.06,.59,.28,.05))
            throw Error("missing marks in exported image")
          await drag(.4,.3,.6,.2)
          await click('footer button:not([class])')
          await click('dialog .primary')
          await wait(()=>!get('dialog'))
          await click('footer .primary')
          await wait(()=>rows()===2)
          await click('.capture')
          await waitCanvas()
          await drag(.5,.5,.2,.2)
          document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}))
          await click('dialog .danger')
          await wait(()=>!get('.editor') && rows()===2)
          await click('.quiet')
          await wait(()=>!get('footer .on'))
          await click('.capture')
          await waitCanvas()
          await click('footer .primary')
          await wait(()=>!get('.editor') && rows()===2)
          await click('.quiet')
          await wait(()=>get('footer .on'))
          await tool("设置")
          const direct='.settings label:nth-of-type(3) input'
          await wait(()=>get(direct)?.checked)
          await click(direct)
          await wait(()=>!get(direct).checked)
          await click('header button')
          await click('.capture')
          await wait(()=>rows()===3 && !get('.editor'))
          await click('.edit-image')
          await waitCanvas()
          await tool('文字')
          await drag(.999,.999)
          const label=get('.options input')
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value').set.call(label,'右下角')
          label.dispatchEvent(new Event('input',{bubbles:true}))
          await wait(()=>get('.options .apply:enabled'))
          await click('footer .primary')
          await wait(()=>rows()===4)
          await click('.edit-image')
          await waitCanvas()
          const edge=get('.stage canvas')
          const buf=edge.getContext('2d').getImageData(edge.width-42,edge.height-16,36,14).data
          if(!buf.some((v,i)=>i%4===0 && v>200 && buf[i+1]<100))throw Error('label lost at bottom right')
          await click('footer button:not([class])')
          await wait(()=>!get('.editor') && rows()===4)
          """, arguments: [:], in: nil, contentWorld: .page)
      print("PASS: full-resolution editor, tools, crop, undo/redo, PNG pixels, history copy, cancel, pause")
      exit(0)
    } catch {
      print("FAIL: \(error)")
      exit(1)
    }
  }
}
