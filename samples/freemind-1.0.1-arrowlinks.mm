<map version="1.0.1">
  <node TEXT="ID 与箭头 1.0.1 合成样本" ID="ID_root">
    <node ID="ID_target" TEXT="目标节点" POSITION="right"/>
    <node TEXT="引用节点" LINK="#ID_target" POSITION="right">
      <arrowlink DESTINATION="ID_root" STARTARROW="Default" ENDARROW="Default" COLOR="#2563eb"/>
    </node>
    <node TEXT="未知扩展属性" POSITION="left" customAttr="keep-me" VSHIFT="20"/>
    <node TEXT="未知子元素" POSITION="left">
      <custom-element foo="bar"><nested>内容</nested></custom-element>
    </node>
  </node>
</map>
