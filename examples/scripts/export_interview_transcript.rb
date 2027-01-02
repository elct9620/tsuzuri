# tsuzuri-api: 1.3

# Takes a recording of several people to a transcript to read in one go, out of two other examples:
# the Macro of transcribe_interview.rb makes the subtitle and its translation, and the Export Format
# of transcript.rb writes them out. Keep all three files in the Scripts folder, and change what fits
# the recording in those two.
#
# The save dialog opens once the subtitle is made and waits there. Cancelling it keeps the subtitle,
# so save it from the Export menu then. Running this Macro again would name the Speakers and
# translate again.

Tsuzuri.macro :export_interview_transcript, label: "Transcribe, then export a transcript" do |context|
  context.run(:transcribe_interview)
  context.export(:transcript)
end
