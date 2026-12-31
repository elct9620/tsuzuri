# tsuzuri-api: 1.0

# Writes the subtitle as a transcript to read: consecutive Segments of one Speaker become one turn,
# headed by the time it starts and who speaks. The subtitle itself stays as it is.

# Whether each turn is headed by the time it starts.
SHOW_TIME = true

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
  turns = segments.chunk_while { |a, b| a.speaker == b.speaker }

  blocks = turns.map do |turn|
    speaker = options[:speakers] ? turn.first.speaker : nil
    name = speaker && (options[:speaker_names][speaker] || speaker)
    heading = [SHOW_TIME ? "[#{clock(turn.first.start_ms)}]" : nil, name].compact.join(" ")

    texts = snapshot.languages.filter_map do |language|
      join_texts(turn.filter_map { |segment| line(segment.texts[language]) }, language)
    end
    [heading, *texts].reject(&:empty?).join("\n")
  end
  blocks.join(options[:blank_lines] ? "\n\n" : "\n") + "\n"
end
