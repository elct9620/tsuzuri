# tsuzuri-api: 1.0

# Writes the subtitle as a transcript to read: consecutive Segments of one Speaker become one turn,
# headed by the time it starts and who speaks. The subtitle itself stays as it is.

# Change these to fit the recording.
# Whether each turn is headed by the time it starts.
SHOW_TIME = true
# Whether a Segment without a Speaker joins the turn of the Speaker on both sides of it. It may be
# someone else's short reply, which nothing in the text shows once it is joined.
JOIN_UNKNOWN = false
# A silence this long starts a new paragraph within a turn.
PARAGRAPH_PAUSE_MS = 2_000
# How many characters a paragraph grows to, by the Language of the original: past the first number
# it ends at a sentence end, past the second at any Segment, as some transcriptions write no
# punctuation to end it at.
PARAGRAPH_CHARS = { "zh-TW" => [150, 200], "ja" => [150, 200], "en" => [400, 600] }.freeze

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

def paragraphs_of(segments, primary)
  sentence_limit, hard_limit = PARAGRAPH_CHARS[primary] || PARAGRAPH_CHARS["en"]
  length = 0
  paragraphs = [[]]
  segments.each do |segment|
    previous = paragraphs.last.last
    if previous
      is_after_pause = segment.start_ms - previous.end_ms >= PARAGRAPH_PAUSE_MS
      is_sentence_over = length >= sentence_limit && sentence_end?(previous.texts[primary] || "")
      if is_after_pause || is_sentence_over || length >= hard_limit
        paragraphs << []
        length = 0
      end
    end
    paragraphs.last << segment
    length += (segment.texts[primary] || "").size
  end
  paragraphs
end

# A text on one line, none for a Language the Segment has no text in.
def line(text)
  text && text.split("\n").join(" ")
end

def clock(ms)
  seconds = ms / 1000
  format("%02d:%02d:%02d", seconds / 3600, seconds / 60 % 60, seconds % 60)
end

Tsuzuri.format :transcript, label: "Transcript (by speaker)", extension: "txt" do |snapshot, options|
  segments = snapshot.segments.reject { |segment| segment.texts.empty? }
  turns = segments.zip(speakers_of(segments)).chunk_while { |(_, a), (_, b)| a == b }

  blocks = turns.flat_map do |pairs|
    turn = pairs.map(&:first)
    speaker = options[:speakers] ? pairs.first.last : nil
    name = speaker && (options[:speaker_names][speaker] || speaker)
    heading = [SHOW_TIME ? "[#{clock(turn.first.start_ms)}]" : nil, name].compact.join(" ")

    texts = paragraphs_of(turn, snapshot.primary).map do |paragraph|
      snapshot.languages.filter_map do |language|
        lines = paragraph.filter_map { |segment| line(segment.texts[language]) }
        join_texts(lines, language)
      end.join("\n")
    end
    texts[0] = "#{heading}\n#{texts[0]}" unless heading.empty?
    texts
  end
  blocks.join(options[:blank_lines] ? "\n\n" : "\n") + "\n"
end
