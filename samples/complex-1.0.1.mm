<map version="1.0.1">
  <node TEXT="复杂导图合成样本" ID="ID_root" COLOR="#1e293b" BACKGROUND_COLOR="#eef2ff" STYLE="bubble">
    <font NAME="SansSerif" SIZE="18" BOLD="true"/>
    <icon BUILTIN="idea"/>
    <icon BUILTIN="star"/>
    <cloud COLOR="#c7d2fe"/>
    <edge COLOR="#6366f1" STYLE="bezier" WIDTH="3"/>
    <richcontent TYPE="NODE"><html><head></head><body><p><b>复杂</b>合成样本</p></body></html></richcontent>
    <attribute NAME="阶段" VALUE="样例"/>
    <node TEXT="右侧分支 A" ID="ID_a" POSITION="right" COLOR="#b91c1c" FOLDED="false">
      <icon BUILTIN="flag"/>
      <richcontent TYPE="NOTE"><html><head></head><body><p>分支 A 的备注</p><ul><li>条目一</li><li>条目二</li></ul></body></html></richcontent>
      <node TEXT="A1" POSITION="right"/>
      <node TEXT="A2" POSITION="right">
        <attribute NAME="负责人" VALUE="示例"/>
      </node>
    </node>
    <node TEXT="右侧分支 B" ID="ID_b" POSITION="right">
      <arrowlink DESTINATION="ID_a" STARTARROW="None" ENDARROW="Default" COLOR="#0ea5e9"/>
      <node TEXT="B1" POSITION="right"/>
    </node>
    <node TEXT="左侧分支 C" ID="ID_c" POSITION="left">
      <font NAME="SansSerif" SIZE="12" ITALIC="true"/>
      <edge COLOR="#f97316" STYLE="linear" WIDTH="1"/>
      <node TEXT="C1" POSITION="left" LINK="#ID_root"/>
    </node>
    <node TEXT="未知扩展" POSITION="left" VSHIFT="10">
      <unknown-data k="v"><child/></unknown-data>
    </node>
  </node>
</map>
