// Experimental single-clock, bounded, non-fallthrough ready/valid FIFO.
// Valid parameter domain: CAPACITY >= 1, DATA_WIDTH >= 1.
module atto_fifo #(
    parameter integer CAPACITY = 4,
    parameter integer DATA_WIDTH = 8
)(
    input wire clk, rst,
    input wire in_valid,
    input wire [DATA_WIDTH-1:0] in_data,
    output wire in_ready,
    output wire out_valid,
    output wire [DATA_WIDTH-1:0] out_data,
    input wire out_ready
);
    localparam integer PTR_W = CAPACITY > 1 ? $clog2(CAPACITY) : 1;
    localparam integer COUNT_W = $clog2(CAPACITY + 1);
    localparam [PTR_W-1:0] LAST = CAPACITY - 1;
    localparam [COUNT_W-1:0] LIMIT = CAPACITY;
    reg [PTR_W-1:0] head, tail;
    reg [COUNT_W-1:0] count;
    reg [DATA_WIDTH-1:0] storage [0:CAPACITY-1];
    assign out_valid = !rst && count != 0;
    assign out_data = out_valid ? storage[head] : {DATA_WIDTH{1'b0}};
    wire pop = out_valid && out_ready;
    assign in_ready = !rst && (count != LIMIT || pop);
    wire put = in_valid && in_ready;
    always @(posedge clk) begin
        if (rst) begin
            head <= 0;
            tail <= 0;
            count <= 0;
        end else begin
            if (pop) head <= head == LAST ? 0 : head + 1'b1;
            if (put) begin
                storage[tail] <= in_data;
                tail <= tail == LAST ? 0 : tail + 1'b1;
            end
            case ({put, pop})
                2'b10: count <= count + 1'b1;
                2'b01: count <= count - 1'b1;
                default: count <= count;
            endcase
        end
    end
endmodule
