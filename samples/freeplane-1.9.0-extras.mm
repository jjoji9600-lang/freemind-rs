<map version="freeplane 1.9.0">
  <attribute_registry SHOW_ATTRIBUTES="selected"/>
  <node TEXT="Freeplane 扩展合成样本" ID="ID_root" FOLDED="false" customNodeAttr="n1">
    <attribute_layout NAME_WIDTH="120"/>
    <attribute NAME="状态" VALUE="进行中"/>
    <attribute NAME="负责人" VALUE="示例"/>
    <node TEXT="子节点" ID="ID_child" POSITION="right" LINK="https://example.com/">
      <icon BUILTIN="button_ok"/>
      <richcontent TYPE="NOTE"><html><head></head><body><p>Freeplane 备注</p></body></html></richcontent>
    </node>
    <hook NAME="accessories/plugins/AutomaticLayout.properties" CLASS="java.util.Properties">
      <entry key="auto.layout" value="true"/>
    </hook>
  </node>
</map>
