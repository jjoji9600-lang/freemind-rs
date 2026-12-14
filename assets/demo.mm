<?xml version="1.0" encoding="UTF-8"?>
<!-- 示例文件：可直接用 FreeMind / Freeplane 打开，也可在 freemind-rs 中编辑 -->
<map version="1.0.1">
  <node TEXT="用 Rust 写思维导图" ID="ID_root">
    <node TEXT="兼容 FreeMind" POSITION="right" ID="ID_1">
      <icon BUILTIN="idea"/>
      <node TEXT="读写 .mm 文件" ID="ID_1_1"/>
      <node TEXT="UTF-8 / GBK 自动识别" ID="ID_1_2"/>
      <node TEXT="保留颜色、图标、备注" ID="ID_1_3">
        <richcontent TYPE="NOTE"><html><head></head><body><p>导出时仍写出 FreeMind 标准结构，</p><p>可直接用 FreeMind 0.9+ / Freeplane 打开。</p></body></html></richcontent>
      </node>
      <node TEXT="箭头链接与自定义属性" ID="ID_1_4"/>
    </node>
    <node TEXT="现代交互" POSITION="right" ID="ID_2">
      <node TEXT="双击编辑、Tab / Enter 建节点" ID="ID_2_1"/>
      <node TEXT="拖动节点挂到新父节点" ID="ID_2_2"/>
      <node TEXT="撤销 / 重做、折叠 / 展开" ID="ID_2_3"/>
    </node>
    <node TEXT="多格式导出" POSITION="right" ID="ID_3" FOLDED="true">
      <node TEXT="PNG 截图" ID="ID_3_1"/>
      <node TEXT="SVG 矢量图" ID="ID_3_2"/>
      <node TEXT="OPML 大纲" ID="ID_3_3"/>
      <node TEXT="Markdown 文档" ID="ID_3_4"/>
    </node>
    <node TEXT="核心技术" POSITION="left" ID="ID_4">
      <node TEXT="Rust 2021" ID="ID_4_1"/>
      <node TEXT="egui / eframe 自绘界面" ID="ID_4_2"/>
      <node TEXT="quick-xml 解析" ID="ID_4_3"/>
    </node>
    <node TEXT="设计要点" POSITION="left" ID="ID_5">
      <node TEXT="根节点居中、左右分支自动布局" ID="ID_5_1"/>
      <node TEXT="加载系统字体渲染中文" ID="ID_5_2"/>
      <node TEXT="浅色纸张主题 + 分支配色" ID="ID_5_3"/>
    </node>
  </node>
</map>
