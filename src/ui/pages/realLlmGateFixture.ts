/**
 * ACCEPTANCE ONLY.
 *
 * The sample story used by the /real-llm-gate page to exercise the formal UI
 * path. It is not a product default, and formal pages must not import it.
 * Keeping it here makes the acceptance fixture the only place tied to a
 * specific story.
 */
export const REAL_LLM_GATE_STORY = {
  idea: '城市记忆档案调查员发现每次修复记忆都会失去自身现实痕迹，必须追查被抹除的姐姐线索。',
  forbidden: '前三章不揭露幕后者，不用梦境推翻前文',
  tags: ['都市悬疑', '成长'],
  storyCore: {
    protagonist: '城市记忆档案调查员沈砚',
    desire: '找回被抹去的姐姐',
    mechanism: '修复记忆会同步抹去现实痕迹',
    conflict: '档案局要求掩盖真相',
    readerPromise: '每章解决一个可验证的小谜题',
  },
  openingGoal: (chapter: number) => `完成第${chapter}章并让实际正文进入正式审计。`,
  chapter4PlanGoal: '用上一阶段 Reality 的真实事实推进下一项调查。',
  chapter4Goal: '推进调查并让真实选择产生可验证后果。',
}
