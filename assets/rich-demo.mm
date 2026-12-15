<map version="1.0.1">
  <node TEXT="富文本与图片演示" ID="ID_root">
    <richcontent TYPE="NODE"><html><head></head><body>
      <p><b>富文本</b> 与 <font color="#2563eb">图片</font></p>
      <p><font color="#64748b">FreeMind 富文本节点 · richcontent TYPE=NODE</font></p>
    </body></html></richcontent>
    <icon BUILTIN="idea"/>
    <node TEXT="文字样式" POSITION="right" ID="ID_style">
      <richcontent TYPE="NODE"><html><head></head><body>
        <p><b>粗体</b>、<i>斜体</i>、<u>下划线</u>、<s>删除线</s></p>
        <p><font color="#e53935">红色</font> <font color="#16a34a">绿色</font> <font color="#7c3aed">紫色</font> <font color="#ea580c">橙色</font></p>
        <p><a href="https://github.com/jjoji9600-lang/freemind-rs">GitHub 仓库链接</a></p>
      </body></html></richcontent>
      <icon BUILTIN="button_ok"/>
    </node>
    <node TEXT="字号与标题" POSITION="right" ID="ID_size">
      <richcontent TYPE="NODE"><html><head></head><body>
        <h3>三级标题</h3>
        <p><span style="font-size:16px;color:#0f766e">16px 青色文字</span> 与普通文字</p>
        <p><font size="5">5 号大字</font> 与普通文字</p>
      </body></html></richcontent>
    </node>
    <node TEXT="列表" POSITION="right" ID="ID_list">
      <richcontent TYPE="NODE"><html><head></head><body>
        <ul><li>第一项：支持粗体</li><li>第二项：支持颜色</li><li>第三项：支持图片</li></ul>
      </body></html></richcontent>
      <icon BUILTIN="bookmark"/>
    </node>
    <node TEXT="图片与文字混排" POSITION="right" ID="ID_image">
      <richcontent TYPE="NODE"><html><head></head><body>
        <p><b>图片示例</b>（相对路径 <font color="#64748b">rich-sample.png</font>）</p>
        <img src="rich-sample.png" width="300"/>
      </body></html></richcontent>
      <icon BUILTIN="attach"/>
    </node>
    <node TEXT="左分支图片" POSITION="left" ID="ID_left_image">
      <richcontent TYPE="NODE"><html><head></head><body>
        <p><font color="#16a34a">左分支</font>同样支持图片与样式</p>
        <img src="rich-sample.png" width="220"/>
      </body></html></richcontent>
      <icon BUILTIN="flag"/>
    </node>
    <node TEXT="纯文本节点（回退）" POSITION="left" ID="ID_plain">
      <node TEXT="子节点仍然可以很普通" POSITION="left" ID="ID_plain_child"/>
    </node>
  </node>
</map>
