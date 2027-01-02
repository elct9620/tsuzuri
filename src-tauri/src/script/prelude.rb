# The script API a Script runs against. Keyword arguments and defaults live here, so the Rust side
# only reads the JSON these methods write.
module Tsuzuri
  class Error < StandardError; end

  Snapshot = Data.define(:primary, :languages, :segments, :checked)
  Segment = Data.define(:start_ms, :end_ms, :speaker, :texts)
  SpeakerTurn = Data.define(:start_ms, :end_ms, :speaker)

  # mruby's Data has no `with`, which reads clearer than building each copy by hand.
  [Snapshot, Segment, SpeakerTurn].each do |type|
    type.class_eval do
      def with(**changes)
        self.class.new(**to_h.merge(changes))
      end
    end
  end

  # What a Macro's block calls. The block runs in a Fiber, and each call leaves it with a request
  # for Tsuzuri to carry out, going on with the Snapshot as it is then.
  class Context
    attr_reader :snapshot

    def initialize(snapshot)
      @snapshot = snapshot
      @fiber = Fiber.current
    end

    def edit
      segments = yield @snapshot
      return nil if segments.nil?
      unless segments.is_a?(Array) && segments.all? { |segment| segment.is_a?(Segment) }
        raise Error, "edit must return an Array of Tsuzuri::Segment or nil"
      end

      __send_request({ kind: "edit", segments: segments.map(&:to_h) })
      @snapshot
    end

    # Transcribes the whole media file with what the Transcribe dialog starts with, in place of the
    # subtitle there is, if any. Answers the positions of the Segments it wrote.
    def transcribe
      __send_request({ kind: "transcribe" })
      (0...@snapshot.segments.size).to_a
    end

    # Gives each Segment the Speaker heard longest during it, as the Diarize dialog does, over the
    # names there are. Answers every SpeakerTurn heard in the media file by when it starts, each
    # with its Speaker's name as a Segment holds it; those of different Speakers may overlap.
    def diarize
      __send_request({ kind: "diarize" })
    end

    # Translates the original into the Language `to` with what the Translate dialog starts with:
    # every Segment, written over a translation there already is, or only those at `segments`,
    # positions in the Snapshot, again into that translation. Answers the positions asked for that
    # hold a text in `to` afterwards.
    def translate(to:, segments: nil)
      language = to.to_s
      raise Error, "translate needs a Language other than the original's" if language == @snapshot.primary

      count = @snapshot.segments.size
      unless segments.nil?
        unless segments.is_a?(Array) && segments.all? { |at| at.is_a?(Integer) && at >= 0 && at < count }
          raise Error, "translate takes segments as positions in the Snapshot"
        end
        return [] if segments.empty?
        unless @snapshot.languages.include?(language)
          raise Error, "translate with segments needs a translation into #{language} to write into"
        end
      end

      __send_request({ kind: "translate", to: language, segments: segments })
      (segments || (0...count).to_a).uniq.sort.select { |at| @snapshot.segments[at].texts.key?(language) }
    end

    # Runs the Macro registered as `id`, by this Script or else by another on this machine, and goes
    # on once it has ended, with the Snapshot as it left it. It starts with the Checked Segments
    # there are.
    def run(id)
      __send_request({ kind: "run", id: id })
      nil
    end

    # Saves the Resource as it is now in the Export Format registered as `id`, by this Script or
    # else by another on this machine, where the user picks in the save dialog, which opens as the
    # Export menu opens it. Answers whether it was saved, false when the user cancelled the dialog.
    def export(id, speakers: true, blank_lines: true)
      __send_request({ kind: "export", id: id, has_speakers: speakers, has_blank_lines: blank_lines })
    end

    # Whether `error` is the refusal Tsuzuri last responded with.
    def __refusal?(error)
      error.equal?(@refusal)
    end

    # Leaves the Macro until Tsuzuri has carried out `request`, answering what it gives back beside
    # the Snapshot, if anything. It raises why when Tsuzuri refuses, or when it could not read the
    # request and so responds with no Snapshot. From a Fiber the Script made, leaving would only go back
    # to the Script.
    def __send_request(request)
      raise Error, "call context from the Macro's own block, not from a Fiber" unless Fiber.current == @fiber

      snapshot, reason, result = Fiber.yield(Tsuzuri.__json(request))
      raise Error, reason unless snapshot

      @snapshot = snapshot
      raise @refusal = Error.new(reason) if reason

      result
    end
  end

  @registrations = {}

  class << self
    def macro(id, label: id.to_s, &block)
      __register(id, { kind: "macro", id: id.to_s, label: label }, block)
    end

    def format(id, label: id.to_s, extension: "txt", &block)
      __register(id, { kind: "export-format", id: id.to_s, label: label, extension: extension }, block)
    end

    def __register(id, registration, block)
      raise Error, "#{registration[:kind]} id must be a Symbol" unless id.is_a?(Symbol)
      raise Error, "#{registration[:kind]} :#{id} needs a block" unless block
      raise Error, ":#{id} is registered twice" if @registrations.key?(id)

      @registrations[id] = [registration, block]
    end

    def __registrations_json
      __json(@registrations.values.map(&:first))
    end

    def __format_text(id, snapshot, options)
      text = __block(id, "export-format").call(snapshot, options)
      raise Error, "export format :#{id} must return a String" unless text.is_a?(String)

      text
    end

    # Runs the Macro until it asks for something, answering the request, or nil once it has ended.
    def __start_macro(id, snapshot)
      block = __block(id, "macro")
      @macro = Fiber.new do
        context = Context.new(snapshot)
        begin
          block.call(context)
          nil
        rescue Error => error
          raise error unless context.__refusal?(error)

          __json({ kind: "fail" })
        end
      end
      @macro.resume
    end

    # Goes on with the Macro as `__start_macro` does, handing the call it left the Snapshot as it is
    # now, why Tsuzuri refused, or nil when it did not, and what the call answers, when anything; no
    # Snapshot when it could not read what the call asked for.
    def __resume_macro(snapshot, reason, result = nil)
      @macro.resume(snapshot, reason, result)
    end

    def __block(id, kind)
      registration, block = @registrations[id.to_sym]
      raise Error, "no #{kind} :#{id}" unless registration && registration[:kind] == kind

      block
    end

    # mruby has no JSON or Regexp, so text is escaped one character at a time.
    def __json(value)
      case value
      when nil then "null"
      when true, false, Integer then value.to_s
      when Symbol then __json(value.to_s)
      when String then __json_string(value)
      when Array then "[#{value.map { |item| __json(item) }.join(",")}]"
      when Hash then "{#{value.map { |key, item| "#{__json(key.to_s)}:#{__json(item)}" }.join(",")}}"
      else raise Error, "cannot hand #{value.class} back to Tsuzuri"
      end
    end

    def __json_string(text)
      escaped = text.each_char.map do |char|
        case char
        when '"' then '\\"'
        when "\\" then "\\\\"
        else char.ord < 0x20 ? "\\u%04x" % char.ord : char
        end
      end
      "\"#{escaped.join}\""
    end
  end
end

# mruby's own `p` and `print` write to the process's output, where a Macro tells Tsuzuri that it
# asks for something, and its `puts` comes with the I/O left out.
module Kernel
  private

  def p(*objects)
    Tsuzuri.__print(objects.map { |object| "#{object.inspect}\n" }.join)
    objects.size > 1 ? objects : objects.first
  end

  def print(*objects)
    Tsuzuri.__print(objects.map(&:to_s).join)
    nil
  end

  def puts(*objects)
    lines = objects.empty? ? [""] : objects.flatten.map(&:to_s)
    Tsuzuri.__print(lines.map { |line| line.end_with?("\n") ? line : "#{line}\n" }.join)
    nil
  end
end
