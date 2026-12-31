# tsuzuri-api: 1.0

# Merges consecutive Segments said by one Speaker, so an interview reads a paragraph at a time and
# can still be edited and played by Segment. With Segments checked, only the checked ones are merged.

# Change these to fit the recording.
# Whether a Segment without a Speaker joins the run of the Speaker on both sides of it. It may be
# someone else's short reply, which nothing in the subtitle shows once it is merged.
JOIN_UNKNOWN = false
# A silence this long ends a run.
RUN_PAUSE_MS = 2_000
# How many characters a merged Segment grows to, by the Language of the original: past the first number
# it ends at a sentence end, past the second at any Segment, as some transcriptions write no
# punctuation to end it at.
RUN_CHARS = { "zh-TW" => [150, 200], "ja" => [150, 200], "en" => [400, 600] }.freeze

SENTENCE_ENDS = ["。", "！", "？", "…", ".", "!", "?"].freeze
CLOSERS = ["」", "』", "）", "”", "\"", ")"].freeze
PAUSES = ["，", "、", "；", "：", ",", ";", ":"].freeze
# What goes between two texts when the first ends without punctuation; a space in other Languages.
COMMAS = { "zh-TW" => "，", "ja" => "、" }.freeze

def sentence_end?(text)
  chars = text.chars
  chars.pop while CLOSERS.include?(chars.last)
  SENTENCE_ENDS.include?(chars.last)
end

def join_texts(texts, language)
  comma = COMMAS[language]
  texts.reduce do |whole, text|
    next "#{whole} #{text}" unless comma

    has_punctuation = sentence_end?(whole) || PAUSES.include?(whole[-1])
    "#{whole}#{has_punctuation ? "" : comma}#{text}"
  end
end

# Who speaks in each Segment, with JOIN_UNKNOWN taking one without a Speaker as the Speaker's heard
# both before and after it.
def speakers_of(segments)
  speakers = segments.map(&:speaker)
  return speakers unless JOIN_UNKNOWN

  after = nil
  next_speakers = speakers.reverse.map { |speaker| after = speaker || after }.reverse
  before = nil
  speakers.zip(next_speakers).map do |speaker, next_speaker|
    before = speaker || before
    speaker || (before == next_speaker ? before : nil)
  end
end

# The positions of the Segments each run holds, those at `targets` alone being merged.
def runs_of(segments, speakers, targets, primary)
  sentence_limit, hard_limit = RUN_CHARS[primary] || RUN_CHARS["en"]
  length = 0
  runs = []
  segments.each_with_index do |segment, index|
    is_same_run = index > 0 && speakers[index] && speakers[index] == speakers[index - 1] &&
                  targets.include?(index) && targets.include?(index - 1)
    if is_same_run
      previous = segments[index - 1]
      is_after_pause = segment.start_ms - previous.end_ms >= RUN_PAUSE_MS
      is_sentence_over = length >= sentence_limit && sentence_end?(previous.texts[primary] || "")
      is_same_run = !(is_after_pause || is_sentence_over || length >= hard_limit)
    end
    unless is_same_run
      runs << []
      length = 0
    end
    runs.last << index
    length += (segment.texts[primary] || "").size
  end
  runs
end

Tsuzuri.macro :merge_runs, label: "Merge a Speaker's runs" do |context|
  context.edit do |snapshot|
    segments = snapshot.segments
    speakers = speakers_of(segments)
    targets = snapshot.checked.empty? ? (0...segments.size).to_a : snapshot.checked
    runs_of(segments, speakers, targets, snapshot.primary).map do |run|
      next segments[run.first] if run.size == 1

      merged_segments = run.map { |index| segments[index] }
      texts = snapshot.languages.to_h do |language|
        [language, join_texts(merged_segments.filter_map { |segment| segment.texts[language] }, language)]
      end
      merged_segments.first.with(
        end_ms: merged_segments.map(&:end_ms).max,
        speaker: speakers[run.first],
        texts: texts.compact
      )
    end
  end
end
