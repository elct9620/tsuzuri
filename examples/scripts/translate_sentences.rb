# tsuzuri-api: 1.1

# Translates a transcription a sentence at a time: the Segments one sentence was cut into become one
# first, since a piece of a sentence is often translated wrong on its own.
#
# It always translates the whole subtitle, whichever Segments are checked, and replaces the
# translation there is, with what was corrected in it by hand. Undo takes that back while the
# Project stays open. To keep a Backup each time as well, turn on "Back up before overwrite" in the
# Project's settings.

# Change these to fit the recording.
# What to translate into, by the Language of the original.
TRANSLATE_TO = { "zh-TW" => "en", "ja" => "zh-TW", "en" => "zh-TW" }.freeze
# Some transcriptions write no punctuation, so these end a sentence too: a silence this long, and
# the most characters a joined Segment holds, by the Language of the original.
SENTENCE_PAUSE_MS = 1_000
SENTENCE_CHARS = { "zh-TW" => 60, "ja" => 60, "en" => 160 }.freeze

SENTENCE_ENDS = ["。", "！", "？", "…", ".", "!", "?"].freeze
CLOSERS = ["」", "』", "）", "”", "\"", ")"].freeze

def sentence_end?(text)
  chars = text.chars
  chars.pop while CLOSERS.include?(chars.last)
  SENTENCE_ENDS.include?(chars.last)
end

# Whether `char` is Chinese or Japanese, which is written without spaces.
def unspaced?(char)
  char.ord >= 0x2E80
end

# The pieces of a sentence as it was before it was cut, which may have been within a word, so no
# punctuation is added.
def join_pieces(texts)
  texts.reduce do |whole, text|
    next "#{whole}#{text}" if whole.empty? || text.empty?

    unspaced?(whole[-1]) || unspaced?(text[0]) ? "#{whole}#{text}" : "#{whole} #{text}"
  end
end

# The Segments in groups of one sentence each, or of a part of one said by one Speaker.
def sentences_of(segments, primary)
  length = 0
  segments.each_with_object([]) do |segment, sentences|
    text = segment.texts[primary] || ""
    previous = sentences.last&.last
    is_same_sentence = previous && previous.speaker == segment.speaker &&
                       !sentence_end?(previous.texts[primary] || "") &&
                       segment.start_ms - previous.end_ms < SENTENCE_PAUSE_MS &&
                       length + text.size <= SENTENCE_CHARS[primary]
    unless is_same_sentence
      sentences << []
      length = 0
    end
    sentences.last << segment
    length += text.size
  end
end

Tsuzuri.macro :translate_sentences, label: "Join cut sentences, then translate" do |context|
  context.edit do |snapshot|
    sentences_of(snapshot.segments, snapshot.primary).map do |pieces|
      next pieces.first if pieces.size == 1

      texts = snapshot.languages.to_h do |language|
        [language, join_pieces(pieces.filter_map { |piece| piece.texts[language] })]
      end
      pieces.first.with(end_ms: pieces.map(&:end_ms).max, texts: texts.compact)
    end
  end
  context.translate(to: TRANSLATE_TO[context.snapshot.primary])
end
