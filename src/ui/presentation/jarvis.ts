import type { BlockReason, ProjectPhase, RunState } from '../../application/contracts'
import { homeNextStep, type HomeNextStep } from './homeNextStep'
import { blockReasonLabels, phaseLabel, projectModeLabel, runStateLabel } from './projectLabels'

export interface JarvisProjectChoice {
  id: string
  title: string
  mode?: 'AUTO' | 'DIRECTOR'
  phase?: ProjectPhase
  runState?: RunState
  pendingDecisions?: number
  committedChapters?: number
  lastOpenedAt?: string
}

export interface JarvisGlobalSummary {
  active: number
  archived?: number
  producing?: number
  waitingDecision?: number
  totalCost?: number
  projects: JarvisProjectChoice[]
}

export interface JarvisContext {
  scope: 'project' | 'global'
  projectId?: string
  projectTitle?: string
  mode?: 'AUTO' | 'DIRECTOR'
  phase?: ProjectPhase
  runState?: RunState
  blockReason?: BlockReason
  committedChapters?: number
  totalCost?: number
  pendingDecisionCount?: number
  latestChapter?: number | null
  currentVolume?: { number: number; title: string } | null
  health?: { label: string; note?: string } | null
  monthlyBudget?: number | null
  page?: string
  global?: JarvisGlobalSummary | null
  /** S3-5: summary of the read-only run report, when already loaded. */
  runReport?: {
    calls: number
    failedCalls: number
    actualCostCents: number
    firstPassRate: number
    firstPassChapters: number
    receiptChapters: number
    qualityAverage: number | null
    humanityAverage: number | null
    selfHealActionCount: number
    pendingDecisionCount: number
    failureClasses: Record<string, number>
  } | null
}

export interface JarvisAction {
  label: string
  to: string
}

export type JarvisOperation =
  | { kind: 'create_work'; title: string; idea: string; mode: 'AUTO' | 'DIRECTOR'; platform: string; length: string; forbidden: string; tags: string[] }
  | { kind: 'generate_directions' }
  | { kind: 'select_pitch'; choice: number | 'recommended' }
  | { kind: 'approve_opening' }
  | { kind: 'start_creating' }

export interface JarvisReply {
  title: string
  answer: string
  points?: string[]
  actions?: JarvisAction[]
  /** When present the dock navigates immediately after answering. */
  navigateTo?: string
  /** Dock executes this through the real store command path and reports the receipt. */
  operation?: JarvisOperation
}

export interface JarvisBriefing {
  title: string
  lines: string[]
  next?: HomeNextStep & { to: string }
  suggestions: string[]
}

export interface JarvisResolution {
  handled: boolean
  reply?: JarvisReply
}

// A command that navigates to another project remounts the dock (keyed by
// project id). Keep the just-produced reply in module memory so the new dock
// can still show the author what was executed; it is consumed once and never
// treated as authoritative project state.
let carriedJarvisReply: JarvisReply | null = null

export function carryJarvisReply(reply: JarvisReply) {
  carriedJarvisReply = reply
}

export function takeJarvisReply(): JarvisReply | null {
  const reply = carriedJarvisReply
  carriedJarvisReply = null
  return reply
}

export function clearJarvisReplyCarry() {
  carriedJarvisReply = null
}

const PROJECT_ROUTES: Array<{ pattern: RegExp; path: string; label: string }> = [
  { pattern: /作品记忆|记忆|记住的细节|写法提醒/, path: '/memory', label: '作品记忆' },
  { pattern: /待决定|待处理|决定箱|决策箱|待办/, path: '/decisions', label: '待决定' },
  { pattern: /写作页|写作进度|生产|创作进度|继续写|写下一章|开始写|运行报告|生产详情/, path: '/production', label: '写作页' },
  { pattern: /卷工作区|分卷|卷规划|卷管理|本卷|下一卷|第\s*\d+\s*卷/, path: '/volumes', label: '卷工作区' },
  { pattern: /故事图谱|图谱|关系图|人物关系/, path: '/graph', label: '故事图谱' },
  { pattern: /稿件|正文|阅读|章节列表|全文/, path: '/read', label: '稿件' },
  { pattern: /历史|修改记录|变更记录|版本记录/, path: '/history', label: '修改记录' },
  { pattern: /完结|完结点|完结度/, path: '/completion', label: '完结度' },
  { pattern: /创作健康|健康|体检|风险检查/, path: '/health', label: '创作健康' },
  { pattern: /作品设置|设置|配置|偏好|模型配置|导出设置|隐私|外观/, path: '/settings', label: '作品设置' },
  { pattern: /市场|题材|定位|卖点/, path: '/market', label: '市场定位' },
  { pattern: /故事方向|方向|选题/, path: '/directions', label: '故事方向' },
  { pattern: /风格卡|创作底稿|底稿|文风|风格/, path: '/craft', label: '创作底稿' },
  { pattern: /故事核心|故事设定|核心设定|设定/, path: '/setup', label: '故事设定' },
  { pattern: /开篇|开篇准备|签约|开篇评估/, path: '/opening', label: '开篇准备' },
  { pattern: /概览|首页|主页|项目首页|作品详情/, path: '', label: '作品概览' },
]

const GLOBAL_ROUTES: Array<{ pattern: RegExp; path: string; label: string }> = [
  { pattern: /作品库|全部作品|作品列表|我的作品|首页/, path: '/projects', label: '作品库' },
  { pattern: /新建作品|创建作品|新书|开新书|写新书/, path: '/projects/new', label: '新建作品' },
  { pattern: /全局设置|应用设置|系统设置|设置/, path: '/settings', label: '应用设置' },
]

const NAV_VERB = /^(?:请|帮我|麻烦|麻烦你|给我|我想|我要)?\s*(?:打开|进入|跳到|切换到|切到|回到|返回|去|到)\s*(.+)$/
const COMMAND_PREFIX = /^(?:请|帮我|麻烦|麻烦你|给我|我想|我要|能不能|可以)\s*/

function cleanInput(input: string): string {
  return input.replace(/[，,。.!！?？~～\s]+$/g, '').trim()
}

function projectRouteFor(target: string) {
  return PROJECT_ROUTES.find(route => route.pattern.test(target))
}

function navPath(ctx: JarvisContext, path: string) {
  return path ? `/projects/${ctx.projectId}${path}` : `/projects/${ctx.projectId}`
}

function nextStepFor(ctx: JarvisContext): JarvisNextStep {
  if (ctx.phase && ctx.runState) {
    const step = homeNextStep(
      { phase: ctx.phase, runState: ctx.runState, blockReason: ctx.blockReason ?? null },
      ctx.pendingDecisionCount ?? 0,
      ctx.latestChapter ?? null,
    )
    return { ...step, to: navPath(ctx, step.path) }
  }
  return { title: '先打开作品概览', note: 'Jarvis 已连接到当前作品，可以继续查看进度或让我带你去具体页面。', action: '打开概览', to: navPath(ctx, ''), path: '' }
}

type JarvisNextStep = HomeNextStep & { to: string }

export function buildJarvisBriefing(ctx: JarvisContext): JarvisBriefing {
  if (ctx.scope === 'global') return buildGlobalBriefing(ctx)
  const lines: string[] = []
  lines.push(`${ctx.projectTitle ? `《${ctx.projectTitle}》` : '当前作品'} · ${projectModeLabel(ctx.mode)} · ${phaseLabel(ctx.phase)} · ${runStateLabel(ctx.runState)}`)
  const progress = ctx.currentVolume
    ? `已提交 ${ctx.committedChapters ?? 0} 章 · 当前第 ${ctx.currentVolume.number} 卷《${ctx.currentVolume.title}》`
    : `已提交 ${ctx.committedChapters ?? 0} 章`
  lines.push(progress)
  if (ctx.blockReason) lines.push(`当前卡点：${blockReasonLabels[ctx.blockReason] ?? '需要处理'}`)
  lines.push(ctx.pendingDecisionCount ? `有 ${ctx.pendingDecisionCount} 件待决定，会先影响接下来的写法` : '当前没有等待你决定的事项')
  if (ctx.totalCost != null) {
    const budget = ctx.monthlyBudget != null ? ` / 月预算 ¥${ctx.monthlyBudget.toFixed(2)}` : ''
    lines.push(`累计花费 ¥${ctx.totalCost.toFixed(2)}${budget}`)
  }
  if (ctx.health?.label) lines.push(`创作健康：${ctx.health.label}${ctx.health.note ? ` · ${ctx.health.note}` : ''}`)
  const next = nextStepFor(ctx)
  return {
    title: 'Jarvis · 当前局势',
    lines,
    next,
    suggestions: ['现在什么情况', '下一步做什么', '打开作品记忆', '查看待决定', '去写作页', '你能做什么'],
  }
}

function buildGlobalBriefing(ctx: JarvisContext): JarvisBriefing {
  const global = ctx.global
  const lines: string[] = []
  if (!global) {
    lines.push('尚未读取到作品库汇总；打开作品库后我会同步真实状态。')
  } else {
    lines.push(`作品库：${global.active} 部进行中${global.archived ? ` · ${global.archived} 部归档` : ''}`)
    if (global.waitingDecision) lines.push(`${global.waitingDecision} 部作品正在等待你决定`)
    if (global.producing) lines.push(`${global.producing} 部作品正在生产`)
    if (global.totalCost != null) lines.push(`累计花费 ¥${global.totalCost.toFixed(2)}`)
    const recent = [...global.projects].sort((a, b) => (b.lastOpenedAt ?? '').localeCompare(a.lastOpenedAt ?? ''))[0]
    if (recent) lines.push(`最近作品：《${recent.title}》${recent.mode ? ` · ${projectModeLabel(recent.mode)}` : ''}`)
  }
  return {
    title: 'Jarvis · 全应用总控',
    lines,
    suggestions: ['我有哪些作品', '打开最近作品', '新建作品', '全局设置', '你能做什么'],
  }
}

function projectNavReply(ctx: JarvisContext, label: string, path: string): JarvisReply {
  const to = navPath(ctx, path)
  return {
    title: 'Jarvis · 已执行',
    answer: `已为你打开${label}。`,
    actions: [{ label: `再次打开${label}`, to }],
    navigateTo: to,
  }
}

function globalNavReply(label: string, path: string): JarvisReply {
  return {
    title: 'Jarvis · 已执行',
    answer: `已为你打开${label}。`,
    actions: [{ label: `再次打开${label}`, to: path }],
    navigateTo: path,
  }
}

const PLATFORM_ALIASES: Array<[string, RegExp]> = [
  ['番茄小说', /番茄/],
  ['七猫小说', /七猫/],
  ['起点中文网', /起点/],
  ['纵横中文网', /纵横/],
  ['晋江文学城', /晋江/],
]

const CREATE_TAGS = ['武侠', '悬疑', '成长', '志怪', '群像', '复仇', '轻喜', '慢热']

function knownPlatform(text: string): string {
  return PLATFORM_ALIASES.find(([, pattern]) => pattern.test(text))?.[0] ?? ''
}

/** Parses a natural-language "create a work" request; returns null when the
 *  sentence is only a navigation command such as "新建作品". */
function parseCreateWork(input: string): JarvisOperation | null {
  const clean = cleanInput(input)
  const wantsCreate = /(?:新建|创建|新开|开一?本|开新书|写一?本|立项)/.test(clean)
  if (!wantsCreate) return null
  const hasContent = /《[^》]+》|想法|构思|讲的是|讲的|关于|内容|故事|题材|主角|写一[个部篇]|叫|名字|书名/.test(clean)
  if (!hasContent) return null
  const quoted = clean.match(/《([^》]+)》/)
  let title = quoted?.[1]?.trim() ?? ''
  const segments = clean.split(/[，,。；;！!？?\n]+/).map(item => item.trim()).filter(Boolean)
  const ideaParts: string[] = []
  const tags: string[] = []
  let platform = ''
  let forbidden = ''
  let mode: 'AUTO' | 'DIRECTOR' = 'DIRECTOR'
  let length = 'AI 推荐'
  let collectingIdea = false
  for (const segment of segments) {
    const titled = segment.match(/(?:名字|标题|书名)(?:叫|是|为)?\s*([^，,。；;！!？?\s]+)/)
    if (!title && titled) title = titled[1].trim()
    if (!title) {
      const named = segment.match(/(?:叫|名为)\s*([^，,。；;！!？?\s]+)/)
      if (named && !/想法|故事/.test(named[1])) title = named[1].trim()
    }
    const foundPlatform = knownPlatform(segment)
    if (foundPlatform) {
      platform = foundPlatform
      collectingIdea = false
      continue
    }
    if (/全自动/.test(segment)) mode = 'AUTO'
    if (/导演/.test(segment)) mode = 'DIRECTOR'
    const lengthMatch = segment.match(/((?:\d+\s*[-–~到至]\s*\d+\s*万)|(?:\d+\s*万以上))字?/)
    if (lengthMatch) {
      length = lengthMatch[1].replace(/\s+/g, '').replace(/字$/, '') + '字'
      collectingIdea = false
      continue
    }
    if (/^(?:不要|别写|别出现|不能有|不希望|拒绝|避免)/.test(segment)) {
      const item = segment.replace(/^(?:不要|别写|别出现|不能有|不希望出现|不希望|拒绝|避免)[:：]?\s*/, '').trim()
      if (item) forbidden = forbidden ? `${forbidden}；${item}` : item
      collectingIdea = false
      continue
    }
    let tagHit = false
    for (const tag of CREATE_TAGS) {
      if (segment === tag || segment.includes(`偏好${tag}`) || segment.includes(`题材${tag}`)) {
        tags.push(tag)
        tagHit = true
      }
    }
    if (tagHit || /(?:作品名称|目标平台|创作模式|期望篇幅|题材方向|内容禁区|偏好|首选|平台|模式|篇幅)/.test(segment)) {
      collectingIdea = false
      continue
    }
    const directIdea = segment.match(/^(?:想法|构思|内容|讲的是|讲的|关于)(?:是|为|：|:)?\s*(.+)$/)
    if (directIdea) {
      ideaParts.push(directIdea[1].trim())
      collectingIdea = true
      continue
    }
    if (/(?:书名|名字|标题)/.test(segment) && !/想法|故事/.test(segment)) {
      collectingIdea = false
      continue
    }
    if (/^(?:帮我|请|麻烦|给我)?\s*(?:新建|创建|新开|开一?本|开新书|写一?本|立项)/.test(segment)) {
      const rest = segment.replace(/^(?:帮我|请|麻烦|给我)?\s*(?:新建|创建|新开|开一?本|开新书|写一?本|立项)\s*(?:一部|一本|一个)?\s*(?:作品|小说|书|故事)?\s*/, '').replace(/《[^》]+》/g, '').trim()
      if (rest && !/^(?:作品|小说|书|故事)?$/.test(rest)) {
        const ideaMatch = rest.match(/(?:想法|构思|内容|讲的是|讲的|关于|写一[个部篇]?)\s*(?:是|为|：|:)?\s*(.+)/)
        if (ideaMatch) ideaParts.push(ideaMatch[1].trim())
        else if (rest.length >= 6 && !/^(?:并|然后|同时)/.test(rest)) ideaParts.push(rest)
        collectingIdea = true
      }
      continue
    }
    if (/^(?:写一[个部篇]|讲一[个部篇]|一个|一部|关于)/.test(segment)) {
      ideaParts.push(segment)
      collectingIdea = true
      continue
    }
    if (collectingIdea) ideaParts.push(segment)
  }
  const idea = ideaParts.join('，').trim() || clean
  if (!platform) {
    return {
      kind: 'create_work',
      title,
      idea,
      mode,
      platform: '',
      length,
      forbidden,
      tags: [...new Set(tags)].slice(0, 4),
    }
  }
  if (title && !idea) {
    // title only: still let the backend normalize, with the idea stated by the author.
  }
  return {
    kind: 'create_work',
    title,
    idea,
    mode,
    platform,
    length,
    forbidden,
    tags: [...new Set(tags)].slice(0, 4),
  }
}

function createWorkReply(input: string): JarvisReply | null {
  const op = parseCreateWork(input)
  if (!op || op.kind !== 'create_work') return null
  if (!op.platform) {
    return {
      title: 'Jarvis · 还缺目标平台',
      answer: `我已经记下你的想法${op.title ? `《${op.title}》` : ''}；新建作品必须选目标平台。请再告诉我平台，例如：“目标平台番茄小说，${op.title ? `名字叫《${op.title}》，` : ''}想法是${op.idea.slice(0, 60)}”。`,
      points: ['可选平台：番茄小说、七猫小说、起点中文网、纵横中文网、晋江文学城。'],
      actions: [{ label: '打开新建作品', to: '/projects/new' }],
    }
  }
  if (!op.idea.trim()) {
    return {
      title: 'Jarvis · 还缺故事想法',
      answer: '请再告诉我这部作品想写什么故事，例如“想法是一个关于名字被篡改的悬疑故事”。',
      actions: [{ label: '打开新建作品', to: '/projects/new' }],
    }
  }
  return {
    title: 'Jarvis · 准备创建作品',
    answer: `将创建《${op.title || '未命名作品'}》，目标平台${op.platform}，${op.mode === 'AUTO' ? '全自动模式' : '导演模式'}，随后生成三份故事方向。`,
    points: [
      `故事想法：${op.idea.slice(0, 80)}`,
      op.forbidden ? `不希望出现：${op.forbidden}` : '没有额外排除项',
    ],
    operation: op,
  }
}

function pitchChoice(input: string): number | 'recommended' | null {
  if (/推荐方向|系统推荐|推荐那[个份]/.test(input)) return 'recommended'
  const match = input.match(/(?:选|选择|采用|用|挑|要)\s*(?:第)?\s*([1-3一二三])\s*(?:个|份|号)?\s*(?:方向|方案)?/)
  if (!match) return null
  const raw = match[1]
  const map: Record<string, number> = { '1': 1, '一': 1, '2': 2, '二': 2, '3': 3, '三': 3 }
  return map[raw] ?? null
}

function projectOperationReply(input: string, ctx: JarvisContext): JarvisReply | null {
  if (/确认开篇|批准开篇|开篇准备确认/.test(input)) {
    return {
      title: 'Jarvis · 确认开篇准备',
      answer: '将确认当前开篇准备并建立第一章最小规划。',
      operation: { kind: 'approve_opening' },
    }
  }
  if (/进入正式创作|开始正式创作|开始写第?一?章|开始生产|帮我开写|开写吧/.test(input)) {
    return {
      title: 'Jarvis · 进入正式创作',
      answer: '将从开篇准备进入正式创作，开始第一章生产。',
      operation: { kind: 'start_creating' },
    }
  }
  if (/生成故事方向|重新生成方向|三份故事方向|推荐故事方向|生成三份方向|出三份方向|生成.*方向/.test(input) && !/打开|进入|去|看故事方向/.test(input)) {
    return {
      title: 'Jarvis · 生成故事方向',
      answer: '将按当前创作约束生成三份故事方向，结果会写入正式记录。',
      operation: { kind: 'generate_directions' },
    }
  }
  const choice = pitchChoice(input)
  if (choice !== null && !/生成|重新/.test(input)) {
    return {
      title: 'Jarvis · 选择故事方向',
      answer: choice === 'recommended' ? '将采用系统推荐的故事方向并进入故事核心。' : `将采用第 ${choice} 份故事方向并进入故事核心。`,
      operation: { kind: 'select_pitch', choice },
    }
  }
  return null
}

function helpReply(ctx: JarvisContext): JarvisReply {
  const scope = ctx.scope === 'global' ? '全应用' : '当前作品'
  return {
    title: 'Jarvis · 能力清单',
    answer: `我是整个应用的 Jarvis：当前在${scope}上下文，可以直接带你去页面、切换作品、查看真实进度和卡点；涉及正式修改时会先给方案，等你说确认再执行。`,
    points: [
      '页面导航：说“打开作品记忆”“去写作页”“打开决定箱”“去设置”',
      '作品创建：说“帮我创建作品《书名》，写一个关于……的故事，目标平台番茄小说，导演模式”',
      '创作动作：在作品里说“生成故事方向”“采用第 1 个方向”“确认开篇准备”“进入正式创作”',
      '作品切换：说“打开《作品名》”“我有哪些作品”“新建作品”',
      '状态诊断：说“现在什么情况”“下一步做什么”“待决定”“预算”“健康”',
      '深度问答：在作品里可以问人物知道什么、伏笔是否回收、设定是否有正文依据等，我会基于正式记录回答',
      '修改执行：说“帮我改……”时先生成修改方案，确认后才执行并重新核对结果',
    ],
    actions: ctx.scope === 'project'
      ? [
          { label: '打开作品记忆', to: navPath(ctx, '/memory') },
          { label: '打开待决定', to: navPath(ctx, '/decisions') },
          { label: '去写作页', to: navPath(ctx, '/production') },
        ]
      : [
          { label: '打开作品库', to: '/projects' },
          { label: '新建作品', to: '/projects/new' },
          { label: '应用设置', to: '/settings' },
        ],
  }
}

function pageGuideReply(ctx: JarvisContext): JarvisReply {
  const page = ctx.page ?? ''
  const guides: Array<{ pattern: RegExp; title: string; answer: string; to: string; label: string }> = [
    { pattern: /作品库/, title: '作品库', answer: '这里是作品库，可以打开、切换或新建作品；也可以直接说“打开《作品名》”或“打开最近作品”。', to: '/projects', label: '刷新作品库' },
    { pattern: /首页|概览/, title: '作品概览', answer: '这里是当前作品的概览：能看到下一步、已提交章数、当前卷、累计费用、最近章节和待决定；可以直接问我“现在什么情况”或让我带你去具体页面。', to: navPath(ctx, ''), label: '刷新概览' },
    { pattern: /新建作品/, title: '新建作品', answer: '这里是新建作品：先选全自动或导演模式并填写作品设定，创建后我会接着告诉你下一步能做什么。', to: '/projects/new', label: '留在新建作品' },
    { pattern: /作品设置/, title: '作品设置', answer: '这里是当前作品的设置：这部作品的月预算、单章预算、模型选择和写作偏好只在这里生效。', to: navPath(ctx, '/settings'), label: '刷新作品设置' },
    { pattern: /应用设置/, title: '应用设置', answer: '这里是应用设置，模型服务、预算和隐私在这里统一管理；作品自己的预算和模型只在作品设置里生效。', to: '/settings', label: '查看应用设置' },
    { pattern: /作品记忆/, title: '作品记忆', answer: '这里是作品记忆，可以看到已经正式记住的细节、暂存细节、写法提醒和写作规矩；每部作品各自独立。', to: navPath(ctx, '/memory'), label: '刷新作品记忆' },
    { pattern: /待决定/, title: '待决定', answer: '这里是待决定，需要你确认、修改或授权的事项都在这里；系统不会替你拿主意。', to: navPath(ctx, '/decisions'), label: '刷新待决定' },
    { pattern: /写作页|写作|生产/, title: '写作页', answer: '这里是写作页，可以准备章纲、开始或暂停章节生产，并查看当前作业进度；如果卡住，可以问我“现在什么情况”。', to: navPath(ctx, '/production'), label: '查看写作页' },
    { pattern: /卷工作区|分卷|卷管理/, title: '卷工作区', answer: '这里是卷工作区，可以看到本卷路线、任务完成情况和关闭准入还缺什么。', to: navPath(ctx, '/volumes'), label: '查看分卷' },
    { pattern: /创作底稿/, title: '创作底稿', answer: '这里是创作底稿与风格卡，用来约束文风、叙事节奏和写作偏好。', to: navPath(ctx, '/craft'), label: '查看创作底稿' },
    { pattern: /故事设定/, title: '故事设定', answer: '这里是故事设定，记录主角、核心冲突、世界规则和故事核心。', to: navPath(ctx, '/setup'), label: '查看故事设定' },
    { pattern: /稿件|阅读/, title: '稿件', answer: '这里是稿件页，可以按版本阅读正式正文、核对来源并导出成品。', to: navPath(ctx, '/read'), label: '查看稿件' },
    { pattern: /创作健康/, title: '创作健康', answer: '这里是创作健康，会检查连续性、节奏和长期结构风险；具体问题可以在这里逐项查看。', to: navPath(ctx, '/health'), label: '刷新创作健康' },
  ]
  const guide = guides.find(item => item.pattern.test(page))
  if (!guide) {
    return {
      title: 'Jarvis · 当前页面',
      answer: '我可以帮你打开页面、切换作品、查看真实进度和卡点，也能基于正式记录回答作品里的细节问题。',
      actions: [
        ...(ctx.scope === 'project' ? [{ label: '回到概览', to: navPath(ctx, '') }, { label: '现在什么情况', to: navPath(ctx, '/production') }] : [{ label: '打开作品库', to: '/projects' }]),
      ],
    }
  }
  return {
    title: `Jarvis · 当前页面：${guide.title}`,
    answer: guide.answer,
    actions: [{ label: guide.label, to: guide.to }],
  }
}

function statusReply(ctx: JarvisContext): JarvisReply {
  const briefing = buildJarvisBriefing(ctx)
  const next = briefing.next
  return {
    title: 'Jarvis · 当前局势',
    answer: next
      ? `${next.title}。${next.note}`
      : briefing.lines[0] ?? '已读取当前真实状态。',
    points: briefing.lines,
    actions: next
      ? [{ label: next.action, to: next.to }]
      : [{ label: '打开作品概览', to: navPath(ctx, '') }],
  }
}

function projectSwitchReply(input: string, ctx: JarvisContext): JarvisReply | null {
  if (!ctx.global) return null
  let name = ''
  let rawTarget = ''
  let explicitQuote = false
  let explicitCommand = false
  const bracket = input.match(/(?:打开|切换到|切到|进入|去|回到|返回)\s*(?:作品)?\s*《([^》]+)》/)
  if (bracket) {
    name = bracket[1].trim()
    rawTarget = name
    explicitQuote = true
    explicitCommand = true
  } else {
    const openVerb = input.match(/^(?:请|帮我|麻烦|麻烦你|给我)?\s*(?:打开|切换到|切到|进入|回到|返回|去)\s*(.*)$/)
    if (openVerb) {
      rawTarget = openVerb[1].trim()
      name = rawTarget.replace(/^(?:小说|作品)/, '').trim()
      explicitCommand = true
    }
    if (!name && ctx.scope === 'global') {
      const matched = ctx.global.projects.find(project => input.includes(project.title))
      if (matched) {
        name = matched.title
        rawTarget = name
        explicitQuote = true
      }
    }
    if (!name && ctx.scope === 'project') {
      const exact = ctx.global.projects.find(project => input.trim() === project.title)
      if (exact) {
        name = exact.title
        rawTarget = name
        explicitQuote = true
      }
    }
  }
  if (!name) return null
  // Inside a work only explicit switching commands (open/switch/title) are handled here;
  // everything else continues to the page navigator or the grounded assistant.
  if (ctx.scope === 'project' && !explicitCommand && !explicitQuote) return null
  if (!explicitQuote && (GLOBAL_ROUTES.some(item => item.pattern.test(rawTarget)) || projectRouteFor(rawTarget))) return null
  const normalized = name.replace(/[《》\s]/g, '')
  const found = ctx.global.projects.find(project => project.title.replace(/\s/g, '') === normalized)
    ?? ctx.global.projects.find(project => project.title.includes(normalized) || normalized.includes(project.title))
  if (found) {
    if (ctx.scope === 'project' && found.id === ctx.projectId) {
      return {
        title: 'Jarvis · 已在当前作品',
        answer: `你已经在《${found.title}》里，已为你打开这部作品的作品概览。`,
        actions: [{ label: '回到作品概览', to: `/projects/${found.id}` }],
        navigateTo: `/projects/${found.id}`,
      }
    }
    return {
      title: ctx.scope === 'project' ? 'Jarvis · 已切换作品' : 'Jarvis · 已切换',
      answer: `已为你打开《${found.title}》${found.mode ? `（${projectModeLabel(found.mode)}）` : ''}。`,
      actions: [{ label: '再次打开作品', to: `/projects/${found.id}` }],
      navigateTo: `/projects/${found.id}`,
    }
  }
  if (ctx.scope === 'project' && !explicitQuote) return null
  const titles = ctx.global.projects.slice(0, 6).map(project => `《${project.title}》`).join('、')
  return {
    title: 'Jarvis · 没找到对应作品',
    answer: titles ? `没有找到“${name}”。作品库里有：${titles}。` : `没有找到“${name}”，作品库目前为空。`,
    actions: [{ label: '打开作品库', to: '/projects' }],
  }
}

function globalReply(input: string, ctx: JarvisContext): JarvisReply {
  const global = ctx.global
  const clean = cleanInput(input)
  if (/^(?:帮助|你能做什么|你会什么|有什么功能|怎么用|使用说明|能帮我做什么|命令|jarvis)/i.test(clean)) {
    return helpReply(ctx)
  }
  if (/这个页面|这一页|这页|这里怎么|这里能|当前页面|我在哪|什么页面/.test(clean)) {
    return pageGuideReply(ctx)
  }
  const created = createWorkReply(clean)
  if (created) return created
  if (/预算|花了多少|费用|成本|花费/.test(clean)) {
    const cost = global?.totalCost != null ? `¥${global.totalCost.toFixed(2)}` : '暂无记录'
    return {
      title: 'Jarvis · 费用总览',
      answer: `作品库累计花费 ${cost}；预算和模型配置在应用设置里统一管理。`,
      points: [
        `进行中作品：${global?.active ?? 0} 部`,
        `等待决定：${global?.waitingDecision ?? 0} 部`,
      ],
      actions: [{ label: '打开应用设置', to: '/settings' }],
    }
  }
  if (/最近作品|继续最近/.test(clean) && !/有哪些|列表/.test(clean)) {
    const recent = global ? [...global.projects].sort((a, b) => (b.lastOpenedAt ?? '').localeCompare(a.lastOpenedAt ?? ''))[0] : undefined
    return recent
      ? {
          title: 'Jarvis · 最近作品',
          answer: `已为你打开最近的作品《${recent.title}》。`,
          actions: [{ label: '再次打开', to: `/projects/${recent.id}` }],
          navigateTo: `/projects/${recent.id}`,
        }
      : {
          title: 'Jarvis · 还没有作品',
          answer: '作品库目前为空，可以先新建一部作品。',
          actions: [{ label: '新建作品', to: '/projects/new' }],
        }
  }
  const switchReply = projectSwitchReply(clean, ctx)
  if (switchReply) return switchReply
  const nav = clean.match(NAV_VERB) ?? clean.match(/^(?:请|帮我|麻烦|给我)?\s*(作品库|全部作品|新建作品|创建作品|新书|开新书|写新书|全局设置|应用设置|系统设置|设置)$/)
  if (nav) {
    const target = nav[1]
    const route = GLOBAL_ROUTES.find(item => item.pattern.test(target))
    if (route) return globalNavReply(route.label, route.path)
    const projectRoute = projectRouteFor(target)
    if (projectRoute) {
      const recent = global ? [...global.projects].sort((a, b) => (b.lastOpenedAt ?? '').localeCompare(a.lastOpenedAt ?? ''))[0] : undefined
      return recent
        ? {
            title: 'Jarvis · 先选一部作品',
            answer: `《${recent.title}》是最近的打开记录；要进具体页面，请先打开作品。`,
            actions: [{ label: '打开最近作品', to: `/projects/${recent.id}` }, { label: '打开作品库', to: '/projects' }],
          }
        : {
            title: 'Jarvis · 先选一部作品',
            answer: '还没有打开过作品。可以新建作品，或先打开作品库选择一部。',
            actions: [{ label: '打开作品库', to: '/projects' }, { label: '新建作品', to: '/projects/new' }],
          }
    }
  }
  if (/最近作品|作品列表|我有哪些作品|我的作品|全部作品|作品库|切换作品|切换一下作品/.test(clean)) {
    const projects = global?.projects ?? []
    const recent = [...projects].sort((a, b) => (b.lastOpenedAt ?? '').localeCompare(a.lastOpenedAt ?? ''))
    const points = recent.slice(0, 6).map(project =>
      `《${project.title}》${project.mode ? ` · ${projectModeLabel(project.mode)}` : ''}${project.pendingDecisions ? ` · ${project.pendingDecisions} 件待决定` : ''}`
    )
    return {
      title: 'Jarvis · 作品库',
      answer: projects.length
        ? `作品库里有 ${projects.length} 部作品，最近的在这里：`
        : '作品库目前为空，可以直接开始新建作品。',
      points: points.length ? points : undefined,
      actions: [{ label: '打开作品库', to: '/projects' }, { label: '新建作品', to: '/projects/new' }],
    }
  }
  if (/系统状态|全局状态|应用状态|整体状态|现在什么情况|状态/.test(clean)) {
    return {
      title: 'Jarvis · 全应用状态',
      answer: global
        ? `作品库 ${global.active} 部进行中，${global.waitingDecision ?? 0} 部等待决定，累计花费 ¥${(global.totalCost ?? 0).toFixed(2)}。`
        : '还没有读取作品库汇总，打开作品库后即可同步。',
      actions: [{ label: '打开作品库', to: '/projects' }, { label: '打开应用设置', to: '/settings' }],
    }
  }
  if (/下一步|接下来做什么|现在该做什么|该干什么/.test(clean)) {
    const recent = global ? [...global.projects].sort((a, b) => (b.lastOpenedAt ?? '').localeCompare(a.lastOpenedAt ?? ''))[0] : undefined
    return recent
      ? {
          title: 'Jarvis · 下一步',
          answer: `先继续最近的作品《${recent.title}》。`,
          actions: [{ label: '打开最近作品', to: `/projects/${recent.id}` }, { label: '新建作品', to: '/projects/new' }],
        }
      : {
          title: 'Jarvis · 下一步',
          answer: '作品库为空，先新建一部作品开始创作。',
          actions: [{ label: '新建作品', to: '/projects/new' }],
        }
  }
  if (/帮助|怎么|如何/.test(clean)) return helpReply(ctx)
  return {
    title: 'Jarvis · 全应用总控',
    answer: '我现在在应用总控模式，可以帮你切换作品、打开页面、查看作品库和费用。先选一部作品后，我可以继续查看它的进度、卡点、记忆和决定。',
    actions: [{ label: '打开作品库', to: '/projects' }, { label: '新建作品', to: '/projects/new' }],
  }
}

export function resolveJarvisIntent(input: string, ctx: JarvisContext): JarvisResolution {
  const clean = cleanInput(input)
  if (!clean) return { handled: false }
  if (ctx.scope === 'global') {
    return { handled: true, reply: globalReply(clean, ctx) }
  }
  if (!ctx.projectId) return { handled: false }
  const normalized = clean.replace(COMMAND_PREFIX, '').trim()

  if (/这个页面|这一页|这页|这里怎么|这里能|当前页面|我在哪|什么页面/.test(normalized)) {
    return { handled: true, reply: pageGuideReply(ctx) }
  }
  if (/^(?:你能做什么|你会什么|有什么功能|帮助|怎么用|使用说明|能帮我做什么|命令)/.test(normalized)) {
    return { handled: true, reply: helpReply(ctx) }
  }
  if (/现在什么情况|当前情况|什么状态|进展如何|进度如何|卡在哪|有什么问题|怎么了|简报|汇报|总结一下/.test(normalized)) {
    return { handled: true, reply: statusReply(ctx) }
  }
  if (/下一步|接下来做什么|现在该做什么|该干什么|下一步做什么/.test(normalized)) {
    return { handled: true, reply: statusReply(ctx) }
  }
  if (/怎么设置预算|预算设置/.test(normalized) && !/打开|进入|去|跳到|回到|返回|切到|切换到/.test(normalized)) {
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 预算设置',
        answer: '月预算和单章预算在设置页的成本控制里调整，修改后会留下变更记录。',
        actions: [{ label: '打开成本控制', to: navPath(ctx, '/settings') }],
      },
    }
  }
  if (/运行报告|自动运行报告|运行情况|运行得怎么样|调用统计|失败分类|自愈动作/.test(normalized) && !/打开|进入|去|跳到/.test(normalized)) {
    const report = ctx.runReport
    if (!report) {
      return {
        handled: true,
        reply: {
          title: 'Jarvis · 运行报告',
          answer: '运行报告在写作页底部的「生产详情」里，可以查看调用、费用、失败分类、质量与人味趋势，并导出 JSON。',
          actions: [{ label: '打开写作页', to: navPath(ctx, '/production') }],
        },
      }
    }
    const failureLabels: Record<string, string> = {
      AUTO_RETRY: '临时失败重试',
      AUTO_REGENERATE: '质量或扣章重生成',
      AUTO_REPLAN: '章纲重新编译',
      BUDGET_OR_QUOTA_EXHAUSTED: '预算或额度耗尽',
      FACT_OR_PLOT_CHANGE: '事实或剧情变更',
      UNKNOWN_REMOTE_OUTCOME: '远端结果未知',
      CONSECUTIVE_FAILURE_THRESHOLD: '连续失败达到上限',
      AUTHOR_DECISION_REQUIRED: '需要作者决定',
    }
    const failures = Object.entries(report.failureClasses).map(([key, value]) => `${failureLabels[key] ?? '其他失败原因'} ${value} 次`).join('、') || '暂无'
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 运行报告',
        answer: `已提交 ${report.receiptChapters} 章有正式回执，首次过闸 ${report.firstPassChapters} 章（${Math.round(report.firstPassRate * 100)}%）；模型调用 ${report.calls} 次，失败 ${report.failedCalls} 次，实际花费 ¥${(report.actualCostCents / 100).toFixed(2)}。`,
        points: [
          `质量均分 ${report.qualityAverage ?? '—'}，人味均分 ${report.humanityAverage ?? '—'}；失败分类：${failures}。`,
          `自愈动作 ${report.selfHealActionCount} 次，待人工决定 ${report.pendingDecisionCount} 项。`,
          '完整明细和 JSON 导出在写作页底部的「生产详情 · 运行报告」。',
        ],
        actions: [{ label: '打开写作页', to: navPath(ctx, '/production') }],
      },
    }
  }
  if (/预算|花了多少|费用|成本|花费/.test(normalized)) {
    const cost = ctx.totalCost != null ? `¥${ctx.totalCost.toFixed(2)}` : '暂无记录'
    const budget = ctx.monthlyBudget != null ? `，月预算 ¥${ctx.monthlyBudget.toFixed(2)}` : ''
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 费用',
        answer: `当前作品累计花费 ${cost}${budget}。`,
        points: ['预算和模型配置只在当前作品的设置里生效，不会影响其他作品。'],
        actions: [{ label: '打开作品设置', to: navPath(ctx, '/settings') }],
      },
    }
  }
  if (/健康|体检/.test(normalized) && !/打开|进入|去|跳到|回到|返回|切到|切换到/.test(normalized)) {
    const health = ctx.health
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 创作健康',
        answer: health?.label ? `当前状态：${health.label}${health.note ? `。${health.note}` : ''}` : '当前还没有可用的创作健康记录。',
        actions: [{ label: '打开创作健康', to: navPath(ctx, '/health') }],
      },
    }
  }
  if (/待决定|待处理|待办|决定箱|决策箱/.test(normalized) && !/打开|进入|去|跳到/.test(normalized)) {
    const pending = ctx.pendingDecisionCount ?? 0
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 待决定',
        answer: pending ? `当前有 ${pending} 件待决定，处理完就能继续推进。` : '当前没有等待你决定的事项。',
        actions: [{ label: '打开待决定', to: navPath(ctx, '/decisions') }],
      },
    }
  }
  if (/怎么导出|导出作品|导出在哪|导出正文/.test(normalized)) {
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 导出',
        answer: '导出正式成品在稿件页：打开稿件后选择版本并导出；默认只导出正式提交的正文，文件写入本机。',
        actions: [{ label: '打开稿件页', to: navPath(ctx, '/read') }, { label: '打开导出设置', to: navPath(ctx, '/settings') }],
      },
    }
  }
  if (/怎么配置模型|模型配置|配置模型|怎么设置模型|api|API/.test(normalized)) {
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 模型配置',
        answer: '模型服务、预算和隐私在设置页里配置；当前作品的设置只会作用于这部作品。',
        actions: [{ label: '打开作品设置', to: navPath(ctx, '/settings') }],
      },
    }
  }
  if (/怎么切换模式|切换模式|创作模式|全自动模式|导演模式/.test(normalized)) {
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 创作模式',
        answer: `当前作品是${projectModeLabel(ctx.mode)}。全自动会减少询问并自动采用推荐方向、自动确认常规提醒；导演模式保留关键选择给你。`,
        points: ['可以在写作页或作品概览的自动创作面板里直接切换全自动或导演模式；自动创作进行中需要先暂停或取消，再切换模式。'],
        actions: [{ label: '打开写作页', to: navPath(ctx, '/production') }, { label: '打开作品概览', to: navPath(ctx, '') }],
      },
    }
  }
  if (/怎么暂停|暂停生产|停止生产|暂停写作/.test(normalized)) {
    return {
      handled: true,
      reply: {
        title: 'Jarvis · 暂停写作',
        answer: '暂停和取消都在写作页顶部操作；正在生成时暂停会等当前步骤安全停下，不会丢失已写入的记录。',
        actions: [{ label: '打开写作页', to: navPath(ctx, '/production') }],
      },
    }
  }
  const created = createWorkReply(normalized)
  if (created) return { handled: true, reply: created }
  const operation = projectOperationReply(normalized, ctx)
  if (operation) return { handled: true, reply: operation }

  const switchReply = projectSwitchReply(normalized, ctx)
  if (switchReply) return { handled: true, reply: switchReply }
  if (/作品库|我有哪些作品|我的作品|全部作品|作品列表|切换作品|切换一下作品|最近作品/.test(normalized)) {
    return { handled: true, reply: globalReply(normalized, { ...ctx, scope: 'global' }) }
  }
  const nav = normalized.match(NAV_VERB) ?? normalized.match(/^(作品库|全部作品|新建作品|创建作品|新书|开新书|写新书|全局设置|应用设置|系统设置|作品记忆|决定箱|写作页|卷工作区|故事图谱|稿件|修改记录|完结度|创作健康|设置|市场定位|故事方向|故事设定|创作底稿|开篇准备|概览)$/)
  if (nav) {
    const target = nav[1]
    if (/作品库|全部作品|作品列表|新建作品|创建作品|新书|开新书|写新书|全局设置|应用设置|系统设置/.test(target)) {
      const globalRoute = GLOBAL_ROUTES.find(item => item.pattern.test(target))
      if (globalRoute) return { handled: true, reply: globalNavReply(globalRoute.label, globalRoute.path) }
    }
    const route = projectRouteFor(target)
    if (route) return { handled: true, reply: projectNavReply(ctx, route.label, route.path) }
  }
  return { handled: false }
}

export function jarvisContextFromProject(
  project: { id?: string; title?: string; mode?: 'AUTO' | 'DIRECTOR'; phase?: ProjectPhase; runState?: RunState; blockReason?: BlockReason; committedChapters?: number; totalCost?: number } | null,
  extras?: {
    pendingDecisionCount?: number
    latestChapter?: number | null
    currentVolume?: { number: number; title: string } | null
    health?: { label: string; note?: string } | null
    monthlyBudget?: number | null
    page?: string
    global?: JarvisGlobalSummary | null
    runReport?: JarvisContext['runReport']
  },
): JarvisContext {
  return {
    scope: 'project',
    projectId: project?.id,
    projectTitle: project?.title,
    mode: project?.mode,
    phase: project?.phase,
    runState: project?.runState,
    blockReason: project?.blockReason ?? null,
    committedChapters: project?.committedChapters ?? 0,
    totalCost: project?.totalCost,
    pendingDecisionCount: extras?.pendingDecisionCount ?? 0,
    latestChapter: extras?.latestChapter ?? null,
    currentVolume: extras?.currentVolume ?? null,
    health: extras?.health ?? null,
    monthlyBudget: extras?.monthlyBudget ?? null,
    page: extras?.page,
    global: extras?.global ?? null,
    runReport: extras?.runReport ?? null,
  }
}
