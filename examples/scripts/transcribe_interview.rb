# tsuzuri-api: 1.2

# Takes a recording of several people to a translated subtitle in one go: transcribes it, tells
# the Speakers apart, joins what one of them says in a row, and translates the result.
#
# It works on the whole recording, whichever Segments are checked. A subtitle there already is
# used as it is instead of transcribing again, but its Speakers are named again and its translation
# is replaced. Each step can be undone on its own while the Project stays open.

# Change these to fit the recording.
# What to translate into, by the Language of the original.
TRANSLATE_TO = { "zh-TW" => "en", "ja" => "zh-TW", "en" => "zh-TW" }.freeze
# How much of the talk heard during a Segment must be its own Speaker's for it to be joined. Below
# this someone else talks in it too, so it stays apart, to be listened to again.
MIN_DOMINANT_SPEAKER_RATIO = 0.8
# A silence this long ends a run of Segments to join.
RUN_PAUSE_MS = 1_000
# How many characters a joined Segment grows to, by the Language of the original: past the first
# number it ends at a sentence end, so the next sentence is not cut in two, and it never holds more
# than the second unless one Segment alone does.
RUN_CHARS = { "zh-TW" => [30, 60], "ja" => [30, 60], "en" => [80, 160] }.freeze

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

# How much of the talk heard during `segment` is its own Speaker's, from 0 to 1.
def dominant_speaker_ratio(segment, turns)
  own_ms = 0
  heard_ms = 0
  turns.each do |turn|
    next if turn.end_ms <= segment.start_ms || turn.start_ms >= segment.end_ms

    overlap_ms = [turn.end_ms, segment.end_ms].min - [turn.start_ms, segment.start_ms].max
    heard_ms += overlap_ms
    own_ms += overlap_ms if turn.speaker == segment.speaker
  end
  heard_ms.zero? ? 0 : own_ms.to_f / heard_ms
end

# The Segments in runs to join, each of one Speaker heard almost alone in it.
def runs_of(segments, turns, primary)
  sentence_limit, hard_limit = RUN_CHARS[primary]
  length = 0
  is_previous_clear = false
  segments.each_with_object([]) do |segment, runs|
    text = segment.texts[primary] || ""
    previous = runs.last&.last
    is_clear = dominant_speaker_ratio(segment, turns) >= MIN_DOMINANT_SPEAKER_RATIO
    is_sentence_over = length >= sentence_limit && sentence_end?(previous.texts[primary] || "")
    is_joined = is_clear && is_previous_clear && previous.speaker == segment.speaker &&
                segment.start_ms - previous.end_ms < RUN_PAUSE_MS &&
                !is_sentence_over && length + text.size <= hard_limit
    unless is_joined
      runs << []
      length = 0
    end
    runs.last << segment
    length += text.size
    is_previous_clear = is_clear
  end
end

Tsuzuri.macro :transcribe_interview, label: "Transcribe, name the Speakers, translate" do |context|
  context.transcribe if context.snapshot.segments.empty?
  turns = context.diarize
  context.edit do |snapshot|
    runs_of(snapshot.segments, turns, snapshot.primary).map do |run|
      next run.first if run.size == 1

      texts = snapshot.languages.to_h do |language|
        [language, join_texts(run.filter_map { |segment| segment.texts[language] }, language)]
      end
      run.first.with(end_ms: run.map(&:end_ms).max, texts: texts.compact)
    end
  end
  context.translate(to: TRANSLATE_TO[context.snapshot.primary])
end
